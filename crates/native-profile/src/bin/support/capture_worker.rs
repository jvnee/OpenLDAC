use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use audio_io::{loopback::Loopback, playback_buffer::PlaybackBuffer};
use ldac_core::{
    Rate,
    encode::{Quality, Stereo},
};
use native_profile::playback::{Control, Latency};

pub struct EncodedAudio {
    pub bytes: Vec<u8>,
    pub audible: bool,
    pub discontinuity: bool,
    pub quality: Quality,
}

pub struct CaptureWorker {
    pub receiver: Receiver<EncodedAudio>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<io::Result<()>>>,
    counters: Arc<CaptureCounters>,
    active: Arc<AtomicBool>,
}

#[derive(Default)]
struct CaptureCounters {
    queue_drops: AtomicU64,
    buffer_resets: AtomicU64,
    captured_frames: AtomicU64,
    capture_discontinuities: AtomicU64,
    inserted_frames: AtomicU64,
    discarded_frames: AtomicU64,
}

impl CaptureWorker {
    pub fn start(
        endpoint: Option<String>,
        rates: &'static [u32],
        control: Arc<Control>,
        latency: Latency,
    ) -> io::Result<(Self, Rate)> {
        let (sender, receiver) = mpsc::sync_channel(48);
        let (ready, format) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let counters = Arc::new(CaptureCounters::default());
        let diagnostics = counters.clone();
        let active = Arc::new(AtomicBool::new(false));
        let activated = active.clone();
        let thread = thread::Builder::new()
            .name("native audio capture".into())
            .spawn(move || {
                let setup = (|| {
                    let priority = crate::audio_thread::AudioThread::enter()?;
                    let capture = if let Some(rate) = control.settings().sample_rate() {
                        Loopback::start_converted(endpoint.as_deref(), rate)
                    } else {
                        match endpoint {
                            Some(id) => Loopback::start_from_endpoint(&id, rates),
                            None => Loopback::start_for_rates(rates),
                        }
                    }
                    .map_err(io::Error::other)?;
                    let rate = Rate::from_hertz(capture.sample_rate())
                        .ok_or_else(|| io::Error::other("unsupported LDAC sample rate"))?;
                    Ok::<_, io::Error>((priority, capture, rate))
                })();
                let (_priority, mut capture, rate) = match setup {
                    Ok(value) => value,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return Err(error);
                    }
                };
                if ready.send(Ok(rate)).is_err() {
                    return Ok(());
                }
                // Negotiate before encoding. Keep WASAPI drained while waiting
                // so connection setup cannot fill the encoded queue with stale audio.
                let mut waiting = std::collections::VecDeque::new();
                while !activated.load(Ordering::Acquire) {
                    if stopping.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    capture.drain(&mut waiting).map_err(io::Error::other)?;
                    waiting.clear();
                    thread::sleep(Duration::from_millis(2));
                }
                let hop = usize::from(rate.samples_per_channel());
                let mut encoder = Stereo::new(rate, control.quality());
                let mut buffer = PlaybackBuffer::with_limits(
                    rate.hertz(),
                    latency.capture_ms(),
                    latency.maximum_pcm_ms(),
                )
                .expect("validated latency preset");
                let mut pcm = [[0.0; 2]; 256];
                let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
                let mut discontinuity = true;
                let mut origin = Instant::now();
                let mut samples = 0_u64;
                let mut comparison = 0;
                let mut voice = None;
                while !stopping.load(Ordering::Acquire) {
                    if buffer.is_ready() {
                        let deadline = origin
                            + Duration::from_secs_f64(samples as f64 / f64::from(rate.hertz()));
                        let now = Instant::now();
                        let late = now.saturating_duration_since(deadline);
                        if late >= Duration::from_millis(32) {
                            origin += late;
                        }
                        thread::sleep(deadline.saturating_duration_since(now));
                    }
                    capture
                        .drain(buffer.capture_queue())
                        .map_err(io::Error::other)?;
                    let (frames, gaps) = capture.capture_counts();
                    diagnostics.captured_frames.store(frames, Ordering::Relaxed);
                    diagnostics
                        .capture_discontinuities
                        .store(gaps, Ordering::Relaxed);
                    diagnostics
                        .inserted_frames
                        .store(capture.inserted_frames(), Ordering::Relaxed);
                    let available = buffer.read(&mut pcm[..hop]);
                    diagnostics
                        .discarded_frames
                        .store(buffer.discarded_frames(), Ordering::Relaxed);
                    if !available {
                        thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    discontinuity |= buffer.needs_clock_reset();
                    if buffer.needs_clock_reset() {
                        diagnostics.buffer_resets.fetch_add(1, Ordering::Relaxed);
                        origin = Instant::now();
                        samples = 0;
                    }
                    let mut audible = false;
                    let settings = control.settings();
                    let depth = settings.pcm_depth().and_then(audio_io::PcmDepth::from_bits);
                    if settings.comparison != comparison {
                        comparison = settings.comparison;
                        voice = if comparison == 0 {
                            None
                        } else {
                            audio_io::voice_preview::VoicePreview::new(
                                rate.hertz(),
                                comparison == 2,
                            )
                        };
                    }
                    for (index, &frame) in pcm[..hop].iter().enumerate() {
                        let [l, r] = voice.as_mut().map_or(frame, |voice| voice.apply(frame));
                        left[index] = depth.map_or(l, |depth| depth.quantize(l));
                        right[index] = depth.map_or(r, |depth| depth.quantize(r));
                        audible |= l.abs() > 0.00001 || r.abs() > 0.00001;
                    }
                    let quality = control.quality();
                    encoder.set_quality(quality);
                    let bytes = encoder
                        .encode(&left[..hop], &right[..hop])
                        .map_err(|error| io::Error::other(format!("LDAC encoder: {error:?}")))?;
                    match sender.try_send(EncodedAudio {
                        bytes,
                        audible,
                        discontinuity,
                        quality,
                    }) {
                        Ok(()) => discontinuity = false,
                        Err(TrySendError::Full(_)) => {
                            diagnostics.queue_drops.fetch_add(1, Ordering::Relaxed);
                            discontinuity = true;
                        }
                        Err(TrySendError::Disconnected(_)) => return Ok(()),
                    }
                    samples += hop as u64;
                }
                Ok(())
            })?;
        let mut worker = Self {
            receiver,
            stop,
            thread: Some(thread),
            counters,
            active,
        };
        match format.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(rate)) => Ok((worker, rate)),
            Ok(Err(error)) => Err(io::Error::other(error)),
            Err(_) => {
                worker.stop.store(true, Ordering::Release);
                // A blocked WASAPI initialization must not block service shutdown.
                worker.thread.take();
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Windows audio capture initialization timed out",
                ))
            }
        }
    }

    pub fn receive(&self) -> io::Result<Option<EncodedAudio>> {
        match self.receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(packet) => Ok(Some(packet)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("native audio capture stopped"))
            }
        }
    }

    pub fn activate(&self) {
        self.active.store(true, Ordering::Release);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    pub fn diagnostics(&self) -> (u64, u64, u64, u64, u64, u64) {
        (
            self.counters.queue_drops.load(Ordering::Relaxed),
            self.counters.buffer_resets.load(Ordering::Relaxed),
            self.counters.captured_frames.load(Ordering::Relaxed),
            self.counters
                .capture_discontinuities
                .load(Ordering::Relaxed),
            self.counters.inserted_frames.load(Ordering::Relaxed),
            self.counters.discarded_frames.load(Ordering::Relaxed),
        )
    }
}

impl Drop for CaptureWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
