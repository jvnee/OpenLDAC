use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

use audio_io::loopback::Loopback;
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

pub(super) fn packet_offset(packets: usize, frames_per_packet: usize) -> Duration {
    Duration::from_secs_f64((packets * frames_per_packet * HOP) as f64 / 48_000.0)
}

pub(super) struct EncodedQueue {
    ready: VecDeque<Vec<u8>>,
    receiver: Receiver<Vec<u8>>,
}

impl EncodedQueue {
    pub(super) fn prime(receiver: Receiver<Vec<u8>>) -> Result<Self, String> {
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

    pub(super) fn next(&mut self) -> Result<Vec<u8>, String> {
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
    quality: Quality,
    frames_per_packet: usize,
    sender: SyncSender<Vec<u8>>,
) -> Result<(), String> {
    let _priority = AudioPriority::enter();
    let capture = Loopback::start()?;
    let mut encoder = Stereo48::new(quality);
    let mut samples = VecDeque::new();
    let mut origin = Instant::now() + Duration::from_millis(32);
    let mut batches = 0;
    let mut dropped = 0;
    let mut max_capture = Duration::ZERO;
    let mut max_encode = Duration::ZERO;
    loop {
        let now = Instant::now();
        let offset = packet_offset(batches, frames_per_packet);
        let delay = now.saturating_duration_since(origin + offset);
        if delay >= Duration::from_millis(32) {
            origin += delay;
        }
        std::thread::sleep((origin + offset).saturating_duration_since(now));
        let measure = Instant::now();
        capture.drain(&mut samples)?;
        let excess = samples.len().saturating_sub(CAPTURE_BUFFER_FRAMES);
        samples.drain(..excess);
        max_capture = max_capture.max(measure.elapsed());

        let measure = Instant::now();
        let mut encoded = Vec::with_capacity(frames_per_packet * quality.frame_bytes());
        for _ in 0..frames_per_packet {
            let mut left = [0.0; HOP];
            let mut right = [0.0; HOP];
            for (l, r) in left.iter_mut().zip(&mut right) {
                [*l, *r] = samples.pop_front().unwrap_or([0.0; 2]);
            }
            encoded.extend(
                encoder
                    .encode(&left, &right)
                    .map_err(|error| format!("Encode Windows audio: {error:?}"))?,
            );
        }
        max_encode = max_encode.max(measure.elapsed());
        match sender.try_send(encoded) {
            Ok(()) => (),
            Err(TrySendError::Full(_)) => dropped += 1,
            Err(TrySendError::Disconnected(_)) => break,
        }
        batches += 1;
    }
    println!(
        "Capture used a bounded queue. Dropped {dropped} full batches. Longest capture and encode steps: {:.1} and {:.1} ms.",
        max_capture.as_secs_f64() * 1000.0,
        max_encode.as_secs_f64() * 1000.0
    );
    Ok(())
}

pub(super) struct AudioPriority(HANDLE);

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
        Self(handle)
    }
}

impl Drop for AudioPriority {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // This is the same thread and the task handle returned by MMCSS.
            unsafe { AvRevertMmThreadCharacteristics(self.0) };
        }
    }
}
