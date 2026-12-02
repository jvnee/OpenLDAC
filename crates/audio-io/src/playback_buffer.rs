//! Keep a small PCM reserve between bursty Windows capture and packet pacing.

use std::collections::VecDeque;

pub struct PlaybackBuffer {
    frames: VecDeque<[f64; 2]>,
    reserve: usize,
    limit: usize,
    ready: bool,
    clock_reset: bool,
    discarded: u64,
}

impl PlaybackBuffer {
    pub fn with_limits(sample_rate: u32, reserve_ms: u32, limit_ms: u32) -> Option<Self> {
        if !(1..=384_000).contains(&sample_rate)
            || reserve_ms == 0
            || reserve_ms > limit_ms
            || limit_ms > 250
        {
            return None;
        }
        let reserve = (sample_rate as usize * reserve_ms as usize / 1000).max(1);
        let limit = (sample_rate as usize * limit_ms as usize / 1000).max(reserve);
        Some(Self {
            frames: VecDeque::with_capacity(limit),
            reserve,
            limit,
            ready: false,
            clock_reset: false,
            discarded: 0,
        })
    }
    pub fn new(sample_rate: u32) -> Self {
        Self::with_limits(sample_rate.clamp(1, 384_000), 40, 125).expect("valid default reserve")
    }

    pub fn capture_queue(&mut self) -> &mut VecDeque<[f64; 2]> {
        &mut self.frames
    }

    /// Returns false until a full reserve is available after an underrun.
    /// Check `needs_clock_reset` after a successful read to restart packet pacing.
    pub fn read(&mut self, output: &mut [[f64; 2]]) -> bool {
        self.clock_reset = false;
        if output.is_empty() {
            return false;
        }
        let excess = self.frames.len().saturating_sub(self.limit);
        if excess != 0 {
            self.discarded += excess as u64;
            self.frames.drain(..excess);
            self.ready = false;
        }
        if self.frames.len() < output.len() {
            self.ready = false;
            return false;
        }
        if !self.ready && self.frames.len() < self.reserve.max(output.len()) {
            return false;
        }
        self.clock_reset = !self.ready;
        self.ready = true;
        for frame in output {
            *frame = self
                .frames
                .pop_front()
                .expect("the full PCM hop was checked");
        }
        true
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn needs_clock_reset(&self) -> bool {
        self.clock_reset
    }

    pub fn discarded_frames(&self) -> u64 {
        self.discarded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_reserve_is_real_and_invalid_sizes_are_rejected() {
        let mut buffer = PlaybackBuffer::with_limits(48_000, 15, 75).unwrap();
        let mut hop = [[0.0; 2]; 128];
        buffer.capture_queue().extend([[0.5; 2]; 719]);
        assert!(!buffer.read(&mut hop));
        buffer.capture_queue().push_back([0.5; 2]);
        assert!(buffer.read(&mut hop));
        for (rate, reserve, limit) in [
            (0, 15, 75),
            (48_000, 0, 75),
            (48_000, 80, 75),
            (48_000, 40, u32::MAX),
            (u32::MAX, 40, 125),
        ] {
            assert!(PlaybackBuffer::with_limits(rate, reserve, limit).is_none());
        }
    }

    #[test]
    fn burst_capture_does_not_insert_silence_between_packets() {
        let mut buffer = PlaybackBuffer::new(48_000);
        let mut hop = [[-1.0; 2]; 128];
        for _ in 0..3 {
            buffer.capture_queue().extend([[0.25; 2]; 480]);
            assert!(!buffer.read(&mut hop));
            assert_eq!(hop, [[-1.0; 2]; 128]);
        }
        buffer.capture_queue().extend([[0.25; 2]; 480]);
        for _ in 0..15 {
            assert!(buffer.read(&mut hop));
            assert_eq!(hop, [[0.25; 2]; 128]);
        }
        assert!(!buffer.read(&mut hop));
        assert!(!buffer.is_ready());
        buffer.capture_queue().extend([[0.5; 2]; 480]);
        assert!(!buffer.read(&mut hop));
        buffer.capture_queue().extend([[0.5; 2]; 1440]);
        assert!(buffer.read(&mut hop));
        assert_eq!(hop, [[0.5; 2]; 128]);
    }

    #[test]
    fn ten_millisecond_capture_batches_keep_a_continuous_sample_clock() {
        let mut buffer = PlaybackBuffer::new(48_000);
        buffer.capture_queue().extend([[0.25; 2]; 1920]);
        let mut hop = [[0.0; 2]; 128];
        assert!(buffer.read(&mut hop));
        assert!(buffer.needs_clock_reset());
        // Deliver 480 captured samples each 10 ms while consuming 128 per hop.
        let mut next_capture = 480;
        for consumed in (128..480000).step_by(128) {
            if consumed >= next_capture {
                buffer.capture_queue().extend([[0.25; 2]; 480]);
                next_capture += 480;
            }
            assert!(buffer.read(&mut hop));
            assert!(!buffer.needs_clock_reset());
            assert_eq!(hop, [[0.25; 2]; 128]);
        }
    }

    #[test]
    fn a_stalled_consumer_drops_old_audio_and_empty_reads_do_not_consume() {
        let mut buffer = PlaybackBuffer::new(48_000);
        buffer.capture_queue().extend([[0.1; 2]; 6000]);
        buffer.capture_queue().extend([[0.2; 2]; 6000]);
        assert!(!buffer.read(&mut []));
        assert_eq!(buffer.capture_queue().len(), 12000);
        let mut hop = [[0.0; 2]; 128];
        assert!(buffer.read(&mut hop));
        assert!(buffer.needs_clock_reset());
        assert_eq!(hop, [[0.2; 2]; 128]);
        assert_eq!(buffer.capture_queue().len(), 6000 - 128);
    }
}
