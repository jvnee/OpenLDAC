use std::{
    io,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use audio_io::{loopback::Loopback, playback_buffer::PlaybackBuffer};
use bt_avdtp::a2dp::{FixedCodec, SbcConfig};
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
    sbc: Arc<OnceLock<(SbcConfig, usize)>>,
    lhdc: Arc<OnceLock<bt_avdtp::lhdc::LhdcV5Config>>,
    aac: Arc<OnceLock<(u32, u16)>>,
    aac_supported: Arc<OnceLock<u32>>,
    source: Arc<OnceLock<(u32, u16, u16)>>,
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
        let sbc = Arc::new(OnceLock::<(SbcConfig, usize)>::new());
        let sbc_config = sbc.clone();
        let lhdc = Arc::new(OnceLock::new());
        let lhdc_config = lhdc.clone();
        let aac = Arc::new(OnceLock::<(u32, u16)>::new());
        let aac_bitrate = aac.clone();
        let aac_supported = Arc::new(OnceLock::new());
        let aac_supported_rate = aac_supported.clone();
        let source = Arc::new(OnceLock::new());
        let source_format = source.clone();
        let thread = thread::Builder::new()
            .name("native audio capture".into())
            .spawn(move || {
                let setup = (|| {
                    let priority = crate::audio_thread::AudioThread::enter()?;
                    let settings = control.settings();
                    let capture = if let Some(rate) = if !settings.is_ldac() {
                        Some(48_000)
                    } else {
                        settings.sample_rate()
                    } {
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
                    let maximum = if settings.codec == 3 { 256_000 } else { 0 };
                    let _ = aac_supported_rate.set(maximum);
                    Ok::<_, io::Error>((priority, capture, rate, settings.codec))
                })();
                let (_priority, mut capture, rate, active_codec) = match setup {
                    Ok(value) => value,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return Err(error);
                    }
                };
                let _ = source_format.set(capture.source_format());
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
                let hop = if aac_bitrate.get().is_some() {
                    1024
                } else if active_codec == 7 {
                    240
                } else {
                    usize::from(rate.samples_per_channel())
                };
                let mut aac_encoder = aac_bitrate
                    .get()
                    .copied()
                    .map(|(bitrate, mtu)| {
                        audio_io::fdk_aac_encoder::FdkAacEncoder::new(bitrate, mtu)
                    })
                    .transpose()
                    .map_err(io::Error::other)?;
                let mut encoder = Stereo::new(rate, control.quality());
                let mut sony = if active_codec == 6 {
                    Some(
                        audio_io::sony_ldac_encoder::SonyLdacEncoder::new(rate.hertz())
                            .map_err(io::Error::other)?,
                    )
                } else {
                    None
                };
                let aptx = match active_codec {
                    4 => Some(FixedCodec::Aptx { hd: false }),
                    5 => Some(FixedCodec::Aptx { hd: true }),
                    7 => lhdc_config.get().copied().map(FixedCodec::LhdcV5),
                    _ => None,
                };
                let mut fixed = sbc_config
                    .get()
                    .copied()
                    .map(|(config, _)| FixedCodec::Sbc(config))
                    .or(aptx)
                    .map(audio_io::fixed_encoder::FixedEncoder::new)
                    .transpose()
                    .map_err(io::Error::other)?;
                let mut buffer = PlaybackBuffer::with_limits(
                    rate.hertz(),
                    latency.capture_ms(),
                    latency.maximum_pcm_ms(),
                )
                .expect("validated latency preset");
                let mut pcm = [[0.0; 2]; 1024];
                let (mut left, mut right) = ([0.0; 1024], [0.0; 1024]);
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
                    let depth = match settings.codec {
                        3 | 4 => Some(16),
                        5 => Some(24),
                        7 => lhdc_config.get().map(|config| config.bits()),
                        _ => settings.pcm_depth(),
                    }
                    .and_then(audio_io::PcmDepth::from_bits);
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
                    let frames = if let Some(aac) = &mut aac_encoder {
                        aac.encode(&left[..hop], &right[..hop])
                            .map_err(io::Error::other)?
                    } else if let Some(sony) = &mut sony {
                        vec![
                            sony.encode(&left[..hop], &right[..hop], quality.frame_bytes())
                                .map_err(io::Error::other)?,
                        ]
                    } else if let Some(fixed) = &mut fixed {
                        let codec = if let Some(&(base, capacity)) = sbc_config.get() {
                            let config = base
                                .with_override(settings.sbc_override)
                                .fit_payload(capacity)
                                .map_err(|error| {
                                    io::Error::other(format!("SBC frame limits: {error:?}"))
                                })?
                                .with_bitpool(settings.sbc_bitpool().unwrap_or(27));
                            fixed.set_sbc_config(config);
                            FixedCodec::Sbc(config)
                        } else {
                            aptx.expect("fixed encoder was initialized from a negotiated codec")
                        };
                        let mut output = Vec::with_capacity(codec.frame_bytes());
                        fixed
                            .append(&left[..hop], &right[..hop], &mut output)
                            .map_err(io::Error::other)?;
                        vec![output]
                    } else {
                        vec![
                            encoder
                                .encode(&left[..hop], &right[..hop])
                                .map_err(|error| {
                                    io::Error::other(format!("LDAC encoder: {error:?}"))
                                })?,
                        ]
                    };
                    for bytes in frames {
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
            sbc,
            lhdc,
            aac,
            aac_supported,
            source,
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

    pub fn receive(&mut self) -> io::Result<Option<EncodedAudio>> {
        match self.receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(packet) => Ok(Some(packet)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(thread) = self.thread.take() {
                    if let Ok(Err(error)) = thread.join() {
                        return Err(error);
                    }
                }
                Err(io::Error::other("native audio capture stopped"))
            }
        }
    }

    pub fn activate(&self) {
        self.active.store(true, Ordering::Release);
    }
    pub fn source_format(&self) -> (u32, u16, u16) {
        *self
            .source
            .get()
            .expect("capture format is set before readiness")
    }
    pub fn activate_sbc(&self, config: SbcConfig, capacity: usize) {
        let _ = self.sbc.set((config, capacity));
        self.activate();
    }
    pub fn activate_lhdc(&self, config: bt_avdtp::lhdc::LhdcV5Config) {
        let _ = self.lhdc.set(config);
        self.activate();
    }
    pub fn activate_aac(&self, bitrate: u32, mtu: u16) {
        let _ = self.aac.set((bitrate, mtu));
        self.activate();
    }
    pub fn maximum_aac_bitrate(&self) -> u32 {
        *self
            .aac_supported
            .get()
            .expect("encoder support is set before capture readiness")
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
