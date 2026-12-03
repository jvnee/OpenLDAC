use std::collections::VecDeque;
use std::io::Read;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

use audio_io::{PcmDepth, loopback::Loopback};
use bt_avdtp::a2dp::{FixedCodec, SbcOptions};
use ldac_core::{
    Rate,
    encode::{Quality, Stereo48},
};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

const HOP: usize = Rate::Hz48000.samples_per_channel() as usize;
const CAPTURE_BUFFER_FRAMES: usize = 48_000 / 8;
const CAPTURE_POLL: Duration = Duration::from_millis(2);

#[path = "sbc_encoder.rs"]
mod sbc_encoder;

pub(super) fn sample_offset(samples: u64) -> Duration {
    Duration::from_secs_f64(samples as f64 / 48_000.0)
}

pub(super) struct Batch {
    pub first_sample: u64,
    pub codec: Option<FixedCodec>,
    pub bytes: Vec<u8>,
    pub samples: u64,
    pub quality: Quality,
    pub depth: Option<PcmDepth>,
    pub adaptive: bool,
}

pub(super) struct EncodedQueue {
    ready: VecDeque<Batch>,
    receiver: Receiver<Batch>,
}

impl EncodedQueue {
    pub(super) fn prime(receiver: Receiver<Batch>) -> Result<Self, String> {
        let mut ready = VecDeque::new();
        for _ in 0..6 {
            ready.push_back(
                receiver
                    .recv_timeout(Duration::from_secs(2))
                    .map_err(|error| format!("Prime live audio buffer: {error}"))?,
            );
        }
        Ok(Self { ready, receiver })
    }

    pub(super) fn next(&mut self) -> Result<Batch, String> {
        match self.ready.pop_front() {
            Some(packet) => Ok(packet),
            None => self
                .receiver
                .recv_timeout(Duration::from_millis(250))
                .map_err(|error| format!("Wait for encoded Windows audio: {error}")),
        }
    }
}

pub(super) fn produce(
    (mut quality, mut fixed): (Quality, Option<FixedCodec>),
    payload_limit: usize,
    bitrate_file: Option<&std::path::Path>,
    radio_limit: &AtomicU32,
    sender: SyncSender<Batch>,
) -> Result<(), String> {
    let _priority = AudioPriority::enter();
    let mut capture = Loopback::start()?;
    if bitrate_file.is_some() {
        println!("OPENLDAC_PCM {:?}", capture.pcm_format());
    }
    let mut encoder = Stereo48::new(quality);
    let mut fixed_encoder = fixed.map(sbc_encoder::FixedEncoder::new).transpose()?;
    let hop = fixed.map_or(HOP, FixedCodec::samples_per_frame);
    let mut ceiling = quality;
    let mut depth = fixed.map(|codec| match codec {
        FixedCodec::Aptx { hd: true } => PcmDepth::Bits24,
        FixedCodec::LhdcV5(config) if config.bits() == 24 => PcmDepth::Bits24,
        _ => PcmDepth::Bits16,
    });
    let mut adaptive = false;
    let mut samples = VecDeque::new();
    let mut origin = Instant::now() + Duration::from_millis(64);
    let mut encoded_samples = 0;
    let mut next_setting = Instant::now();
    let mut dropped = 0;
    let mut missing_samples = 0_u64;
    let mut discarded_samples = 0_u64;
    let mut max_capture = Duration::ZERO;
    let mut max_encode = Duration::ZERO;
    loop {
        let now = Instant::now();
        let offset = sample_offset(encoded_samples);
        let delay = now.saturating_duration_since(origin + offset);
        if delay >= Duration::from_millis(32) {
            origin += delay;
        }
        // Capture cadence must not depend on codec packet duration. Low SBC
        // bitpools can put 40 ms in one packet, longer than an engine period.
        while Instant::now() < origin + offset {
            let measure = Instant::now();
            capture.drain(&mut samples)?;
            max_capture = max_capture.max(measure.elapsed());
            std::thread::sleep(
                (origin + offset)
                    .saturating_duration_since(Instant::now())
                    .min(CAPTURE_POLL),
            );
        }
        if now >= next_setting {
            if let Some(FixedCodec::Sbc(config)) = fixed {
                next_setting = now + Duration::from_millis(100);
                if let Some(options) = bitrate_file.and_then(read_sbc_options) {
                    let next = config.with_bitpool(options.bitpool);
                    if next.frame_bytes() <= payload_limit {
                        fixed = Some(FixedCodec::Sbc(next));
                        if let Some(encoder) = &mut fixed_encoder {
                            encoder.set_sbc_config(next);
                        }
                    }
                }
            }
        }
        if fixed.is_none() && now >= next_setting {
            next_setting = now + Duration::from_millis(250);
            if let Some(value) = bitrate_file.and_then(read_settings) {
                let mut fields = value.split_whitespace();
                if let Some(requested) = fields
                    .next()
                    .and_then(|value| value.parse().ok())
                    .and_then(Quality::from_kbps)
                    .filter(|requested| requested.frame_bytes() <= payload_limit)
                {
                    ceiling = requested;
                }
                if let Some(requested) = fields
                    .next()
                    .and_then(|value| value.parse().ok())
                    .and_then(PcmDepth::from_bits)
                {
                    depth = Some(requested);
                }
                if let Some(mode) = fields.next() {
                    adaptive = mode == "auto";
                }
            }
        }
        let requested = if adaptive {
            let limit = radio_limit.load(Ordering::Relaxed);
            Quality::from_kbps(limit.min(ceiling.frame_bytes() as u32 * 3)).unwrap_or(ceiling)
        } else {
            ceiling
        };
        if requested != quality {
            quality = requested;
            encoder.set_quality(quality);
        }
        let frame_bytes = fixed.map_or_else(|| quality.frame_bytes(), FixedCodec::frame_bytes);
        let frames_per_packet =
            (payload_limit / frame_bytes).min(if matches!(fixed, Some(FixedCodec::Opus(_))) {
                1
            } else {
                15
            });
        if frames_per_packet == 0 {
            return Err("Media MTU cannot fit one encoded frame".into());
        }
        let measure = Instant::now();
        capture.drain(&mut samples)?;
        let excess = samples.len().saturating_sub(CAPTURE_BUFFER_FRAMES);
        discarded_samples += excess as u64;
        samples.drain(..excess);
        max_capture = max_capture.max(measure.elapsed());

        let measure = Instant::now();
        let mut encoded = Vec::with_capacity(frames_per_packet * frame_bytes);
        for _ in 0..frames_per_packet {
            let mut left = [0.0; 960];
            let mut right = [0.0; 960];
            for (l, r) in left[..hop].iter_mut().zip(&mut right[..hop]) {
                let frame = samples.pop_front().unwrap_or_else(|| {
                    missing_samples += 1;
                    [0.0; 2]
                });
                [*l, *r] = match depth {
                    Some(depth) => frame.map(|sample| depth.quantize(sample)),
                    None => frame,
                };
            }
            if let Some(encoder) = &mut fixed_encoder {
                encoder.append(&left[..hop], &right[..hop], &mut encoded)?;
            } else {
                encoded.extend(
                    encoder
                        .encode(
                            left[..HOP].try_into().expect("fixed LDAC hop"),
                            right[..HOP].try_into().expect("fixed LDAC hop"),
                        )
                        .map_err(|error| format!("Encode Windows audio: {error:?}"))?,
                );
            }
        }
        max_encode = max_encode.max(measure.elapsed());
        let batch_samples = (frames_per_packet * hop) as u64;
        match sender.try_send(Batch {
            first_sample: encoded_samples,
            codec: fixed,
            bytes: encoded,
            samples: batch_samples,
            quality,
            depth,
            adaptive,
        }) {
            Ok(()) => (),
            Err(TrySendError::Full(_)) => dropped += 1,
            Err(TrySendError::Disconnected(_)) => break,
        }
        encoded_samples += batch_samples;
    }
    println!(
        "Capture used a bounded queue. Dropped {dropped} full batches. Missing PCM frames: {missing_samples}. Longest capture and encode steps: {:.1} and {:.1} ms.",
        max_capture.as_secs_f64() * 1000.0,
        max_encode.as_secs_f64() * 1000.0
    );
    let (captured, discontinuities) = capture.capture_counts();
    println!(
        "OPENLDAC_CAPTURE frames={captured} discontinuities={discontinuities} discarded={discarded_samples}"
    );
    Ok(())
}

pub(super) fn read_sbc_options(path: &std::path::Path) -> Option<SbcOptions> {
    SbcOptions::from_control(&read_settings(path)?)
}

fn read_settings(path: &std::path::Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut value = String::new();
    file.take(65).read_to_string(&mut value).ok()?;
    (value.len() <= 64).then_some(value)
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}

pub(super) struct AudioPriority {
    task: HANDLE,
    fine_timer: bool,
}

impl AudioPriority {
    pub(super) fn enter() -> Self {
        let mut task_index = 0;
        // MMCSS changes only the calling thread. Its task handle is kept until Drop.
        let handle =
            unsafe { AvSetMmThreadCharacteristicsW(windows_sys::w!("Pro Audio"), &mut task_index) };
        if handle.is_null() {
            eprintln!(
                "Could not register multimedia thread priority: {}",
                std::io::Error::last_os_error()
            );
        }
        // Scope the finer scheduling request to active audio, including failure paths.
        let fine_timer = unsafe { timeBeginPeriod(1) } == 0;
        Self {
            task: handle,
            fine_timer,
        }
    }
}

impl Drop for AudioPriority {
    fn drop(&mut self) {
        if self.fine_timer {
            unsafe { timeEndPeriod(1) };
        }
        if !self.task.is_null() {
            // This is the same thread and the task handle returned by MMCSS.
            unsafe { AvRevertMmThreadCharacteristics(self.task) };
        }
    }
}
