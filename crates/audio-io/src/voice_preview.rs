//! A bandwidth comparison, not a CVSD or mSBC encoder.

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}
impl Biquad {
    fn filter(rate: u32, cutoff: f64, high: bool) -> Self {
        let w = std::f64::consts::TAU * cutoff / f64::from(rate);
        let c = w.cos();
        let alpha = w.sin() / 2.0_f64.sqrt();
        let base = if high {
            (1.0 + c) / 2.0
        } else {
            (1.0 - c) / 2.0
        };
        let norm = 1.0 + alpha;
        Self {
            b: [
                base / norm,
                if high {
                    -2.0 * base / norm
                } else {
                    2.0 * base / norm
                },
                base / norm,
            ],
            a: [-2.0 * c / norm, (1.0 - alpha) / norm],
            z: [0.0; 2],
        }
    }
    fn apply(&mut self, value: f64) -> f64 {
        let output = self.b[0] * value + self.z[0];
        self.z[0] = self.b[1] * value - self.a[0] * output + self.z[1];
        self.z[1] = self.b[2] * value - self.a[1] * output;
        output
    }
}

pub struct VoicePreview {
    high: Biquad,
    low: [Biquad; 2],
}
impl VoicePreview {
    pub fn new(rate: u32, wide: bool) -> Option<Self> {
        if ![44_100, 48_000, 88_200, 96_000].contains(&rate) {
            return None;
        }
        let cutoff = if wide { 7000.0 } else { 3400.0 };
        Some(Self {
            high: Biquad::filter(rate, if wide { 100.0 } else { 300.0 }, true),
            low: [Biquad::filter(rate, cutoff, false); 2],
        })
    }
    pub fn apply(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let mut value = self.high.apply((frame[0] + frame[1]) * 0.5);
        for filter in &mut self.low {
            value = filter.apply(value);
        }
        let value = crate::PcmDepth::Bits16.quantize(value);
        [value; 2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rms(hz: f64, wide: bool) -> f64 {
        let mut filter = VoicePreview::new(48_000, wide).unwrap();
        let mut sum = 0.0;
        for n in 0..48_000 {
            let value = (std::f64::consts::TAU * hz * n as f64 / 48_000.0).sin() * 0.25;
            let out = filter.apply([value; 2]);
            assert_eq!(out[0], out[1]);
            if n >= 24_000 {
                sum += out[0] * out[0];
            }
        }
        (sum / 24_000.0).sqrt()
    }
    #[test]
    fn comparison_is_mono_bandlimited_and_stable() {
        assert!(rms(1000.0, false) > 0.15);
        assert!(rms(12_000.0, false) < 0.002);
        assert!(rms(6000.0, true) > rms(6000.0, false) * 3.0);
        let mut filter = VoicePreview::new(96_000, false).unwrap();
        for _ in 0..1000 {
            assert_eq!(filter.apply([0.5, -0.5]), [0.0; 2]);
        }
    }
}
