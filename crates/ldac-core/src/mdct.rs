//! Lapped analysis transform for a single PCM channel.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::Rate;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    BlockSize,
    NonFinitePcm,
}

/// One channel of MDCT analysis state with a half-frame overlap.
///
/// The first call uses zero history. Feed a final block of zeros to emit the
/// trailing overlap. Use a separate instance for each channel.
pub struct Analysis {
    previous: Vec<f64>,
    basis: Vec<f64>,
}

impl Analysis {
    pub fn new(rate: Rate) -> Self {
        let samples = usize::from(rate.samples_per_channel());
        let size = f64::from(rate.samples_per_channel());
        let mut basis = Vec::with_capacity(2 * samples * samples);
        for bin in 0..samples {
            for sample in 0..2 * samples {
                let phase = PI / size * (sample as f64 + 0.5);
                let window = (phase * 0.5).sin().powi(2);
                let cosine = ((phase + FRAC_PI_2) * (bin as f64 + 0.5)).cos();
                basis.push(window * cosine * (2.0 / size));
            }
        }
        Self {
            previous: vec![0.0; samples],
            basis,
        }
    }

    /// Transform one hop of finite normalized PCM into frequency-ordered bins.
    /// Each slice has `Rate::samples_per_channel()` elements.
    pub fn transform(&mut self, pcm: &[f64], spectrum: &mut [f64]) -> Result<(), Error> {
        let samples = self.previous.len();
        if pcm.len() != samples || spectrum.len() != samples {
            return Err(Error::BlockSize);
        }
        if pcm.iter().any(|sample| !sample.is_finite()) {
            return Err(Error::NonFinitePcm);
        }
        for (coefficient, weights) in spectrum
            .iter_mut()
            .zip(self.basis.chunks_exact(2 * samples))
        {
            *coefficient = self
                .previous
                .iter()
                .chain(pcm)
                .zip(weights)
                .map(|(sample, weight)| sample * weight)
                .sum();
        }
        self.previous.copy_from_slice(pcm);
        Ok(())
    }
}
