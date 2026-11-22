//! Fixed-rate 48 kHz stereo LDAC encoding.

use crate::mdct::Analysis;
use crate::spectrum::{apply_scale, scale_factor_index, unit_widths};
use crate::{Channels, Header, Rate};

const HOP: usize = Rate::Hz48000.samples_per_channel() as usize;
const UNITS: usize = 26;
const HEADER_BITS: usize = 34 + 2 * 3 + UNITS * (5 + 1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Quality {
    Kbps660,
    Kbps990,
}

impl Quality {
    pub const fn frame_bytes(self) -> usize {
        match self {
            Self::Kbps660 => 220,
            Self::Kbps990 => 330,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidPcm,
    BitBudget,
}

/// Encodes stereo with shared per-band scale factors and a flat precision gradient.
pub struct Stereo48 {
    quality: Quality,
    left: Analysis,
    right: Analysis,
}

impl Stereo48 {
    pub fn new(quality: Quality) -> Self {
        Self {
            quality,
            left: Analysis::new(Rate::Hz48000),
            right: Analysis::new(Rate::Hz48000),
        }
    }

    /// Encode one hop per channel. Feed a final zero hop to emit trailing overlap.
    pub fn encode(&mut self, left: &[f64; HOP], right: &[f64; HOP]) -> Result<Vec<u8>, Error> {
        if left
            .iter()
            .chain(right)
            .any(|sample| !(-1.0..=1.0).contains(sample))
        {
            return Err(Error::InvalidPcm);
        }
        let mut l = [0.0; HOP];
        let mut r = [0.0; HOP];
        self.left
            .transform(left, &mut l)
            .map_err(|_| Error::InvalidPcm)?;
        self.right
            .transform(right, &mut r)
            .map_err(|_| Error::InvalidPcm)?;

        // Shared indices let the right channel use zero scale factor deltas.
        let mut indices = [0; UNITS];
        let mut start = 0;
        for (width, index) in unit_widths().zip(&mut indices) {
            let end = start + width;
            let peak = l[start..end]
                .iter()
                .chain(&r[start..end])
                .fold(0.0_f64, |peak, bin| peak.max(bin.abs()));
            *index = scale_factor_index(peak);
            apply_scale(&mut l[start..end], *index);
            apply_scale(&mut r[start..end], *index);
            start = end;
        }

        let frame_bytes = self.quality.frame_bytes();
        let payload_bytes = frame_bytes - Header::SIZE;
        let (offset, widths) = (17..=31)
            .find_map(|offset| {
                // All units receive the one-bit precision adjustment. The
                // minimum width is then three bits per bin, with no vector codes.
                let widths = indices.map(|index| index.saturating_sub(offset).max(1) + 2);
                let spectral_bits: usize = unit_widths()
                    .zip(widths)
                    .map(|(bins, bits)| bins * usize::from(bits))
                    .sum();
                (HEADER_BITS + 2 * spectral_bits <= payload_bytes * 8).then_some((offset, widths))
            })
            .ok_or(Error::BitBudget)?;

        let header = Header::new(Rate::Hz48000, Channels::Stereo, payload_bytes as u16, 0)
            .map_err(|_| Error::BitBudget)?;
        let mut bits = BitWriter {
            bytes: header.bytes().to_vec(),
            used: 0,
        };
        bits.write(10, 4); // Twelve bands, encoded with an offset of two.
        bits.write(0, 1); // No band extension.
        bits.write(0, 2); // Gradient mode zero.
        bits.write(0, 6); // Start at unit zero.
        bits.write(0, 6); // End at unit one, encoded minus one.
        bits.write(u32::from(offset), 5);
        bits.write(u32::from(offset), 5);
        bits.write(UNITS as u32, 5);

        bits.write(1, 1);
        bits.write(3, 2); // Raw five-bit scale factors on the left.
        for index in indices {
            bits.write(u32::from(index), 5);
        }
        bits.write_spectrum(&l, widths);

        bits.write(1, 1);
        bits.write(0, 2); // Two-bit delta alphabet on the right.
        bits.write(0, UNITS as u8); // A zero delta is a single zero bit.
        bits.write_spectrum(&r, widths);
        bits.bytes.resize(frame_bytes, 0x01);
        Ok(bits.bytes)
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    used: u8,
}

impl BitWriter {
    fn write(&mut self, value: u32, width: u8) {
        for shift in (0..width).rev() {
            if self.used == 0 {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |= ((value >> shift) as u8 & 1) << (7 - self.used);
            self.used = (self.used + 1) % 8;
        }
    }

    fn write_spectrum(&mut self, bins: &[f64], widths: [u8; UNITS]) {
        let mut start = 0;
        for (unit, bits) in unit_widths().zip(widths) {
            let end = start + unit;
            let magnitude = f64::from(1_u32 << (bits - 1)) - 0.5;
            let mask = (1_u32 << bits) - 1;
            for &bin in &bins[start..end] {
                let quantized = (bin * magnitude).round_ties_even() as i32;
                self.write(quantized as u32 & mask, bits);
            }
            start = end;
        }
    }
}
