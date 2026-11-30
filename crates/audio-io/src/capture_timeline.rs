//! Preserve buffered audio across capture notifications and account for real gaps.

use std::collections::VecDeque;

pub struct CaptureTimeline {
    next: Option<u64>,
    maximum_gap: u64,
    inserted: u64,
}

impl CaptureTimeline {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            next: None,
            maximum_gap: u64::from(sample_rate / 10),
            inserted: 0,
        }
    }

    pub fn before_packet(
        &mut self,
        output: &mut VecDeque<[f64; 2]>,
        position: Option<u64>,
        frames: usize,
        discontinuous: bool,
    ) {
        if frames == 0 {
            return;
        }
        let Some(position) = position else {
            self.next = None;
            return;
        };
        if let Some(next) = self.next {
            let gap = position.saturating_sub(next);
            if discontinuous && gap <= self.maximum_gap {
                output.extend(std::iter::repeat_n([0.0; 2], gap as usize));
                self.inserted += gap;
            }
        }
        self.next = position.checked_add(frames as u64);
    }

    pub fn inserted_frames(&self) -> u64 {
        self.inserted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_positions_preserve_the_existing_reserve() {
        let mut clock = CaptureTimeline::new(48_000);
        let mut queue = VecDeque::from([[0.25; 2]; 1920]);
        clock.before_packet(&mut queue, Some(0), 480, true);
        clock.before_packet(&mut queue, Some(480), 480, false);
        assert_eq!(queue, VecDeque::from([[0.25; 2]; 1920]));
    }

    #[test]
    fn a_real_gap_inserts_only_the_missing_samples() {
        let mut clock = CaptureTimeline::new(48_000);
        let mut queue = VecDeque::from([[0.25; 2]; 5]);
        clock.before_packet(&mut queue, Some(0), 480, true);
        clock.before_packet(&mut queue, Some(483), 480, true);
        assert_eq!(queue.len(), 8);
        assert_eq!(queue[4], [0.25; 2]);
        assert_eq!(queue[5], [0.0; 2]);
    }

    #[test]
    fn continuous_packets_never_synthesize_audio_from_device_positions() {
        let mut clock = CaptureTimeline::new(48_000);
        let mut queue = VecDeque::from([[0.5; 2]; 1920]);
        clock.before_packet(&mut queue, Some(0), 480, true);
        clock.before_packet(&mut queue, Some(960), 480, false);
        assert_eq!(queue.len(), 1920);
        assert_eq!(clock.inserted_frames(), 0);
    }

    #[test]
    fn invalid_rewound_and_large_positions_do_not_allocate_unbounded_silence() {
        let mut clock = CaptureTimeline::new(48_000);
        let mut queue = VecDeque::new();
        for position in [Some(0), None, Some(99_000), Some(0), Some(u64::MAX)] {
            clock.before_packet(&mut queue, position, 480, true);
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn empty_packets_do_not_advance_or_pad_the_capture_clock() {
        let mut clock = CaptureTimeline::new(48_000);
        let mut queue = VecDeque::new();
        clock.before_packet(&mut queue, Some(0), 480, true);
        clock.before_packet(&mut queue, Some(960), 0, true);
        clock.before_packet(&mut queue, Some(480), 480, false);
        assert!(queue.is_empty());
    }
}
