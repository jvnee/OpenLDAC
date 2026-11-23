//! LDAC bitrate limits from one-second observations of the Classic link.

#[derive(Default)]
pub struct AdaptiveBitrate {
    tier: usize,
    weak_windows: u8,
    clear_windows: u8,
}

impl AdaptiveBitrate {
    /// React to sustained trouble quickly and recover one tier at a time.
    pub fn observe(&mut self, weak: bool) -> u32 {
        if weak {
            self.clear_windows = 0;
            self.weak_windows += 1;
            if self.weak_windows == 2 {
                self.tier = (self.tier + 1).min(2);
                self.weak_windows = 0;
            }
        } else {
            self.weak_windows = 0;
            self.clear_windows += 1;
            if self.clear_windows == 8 {
                self.tier = self.tier.saturating_sub(1);
                self.clear_windows = 0;
            }
        }
        [990, 660, 330][self.tier]
    }
}
