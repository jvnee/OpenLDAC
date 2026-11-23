//! Fixed-rate stereo LDAC encoding.

use crate::mdct::Analysis;
use crate::spectrum::{apply_scale, scale_factor_index, unit_widths};
use crate::{Channels, Header, Rate};

const HOP: usize = Rate::Hz48000.samples_per_channel() as usize;
const UNITS: usize = 26;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Quality {
    Kbps330,
    Kbps660,
    Kbps990,
}

impl Quality {
    pub const fn from_kbps(kbps: u32) -> Option<Self> {
        match kbps {
            330 => Some(Self::Kbps330),
            660 => Some(Self::Kbps660),
            990 => Some(Self::Kbps990),
            _ => None,
        }
    }

    pub const fn frame_bytes(self) -> usize {
        match self {
            Self::Kbps330 => 110,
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

/// Encodes stereo with shared scale factors and a piecewise constant precision gradient.
pub struct Stereo48 {
    encoder: Stereo,
}

impl Stereo48 {
    pub fn new(quality: Quality) -> Self {
        Self {
            encoder: Stereo::new(Rate::Hz48000, quality),
        }
    }

    pub fn set_quality(&mut self, quality: Quality) {
        self.encoder.set_quality(quality);
    }

    /// Encode one hop per channel. Feed a final zero hop to emit trailing overlap.
    pub fn encode(&mut self, left: &[f64; HOP], right: &[f64; HOP]) -> Result<Vec<u8>, Error> {
        self.encoder.encode(left, right)
    }
}

/// Encodes stereo at any LDAC sample rate using its native transform size.
pub struct Stereo {
    rate: Rate,
    quality: Quality,
    left: Analysis,
    right: Analysis,
}

impl Stereo {
    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
    }

    pub fn new(rate: Rate, quality: Quality) -> Self {
        Self {
            rate,
            quality,
            left: Analysis::new(rate),
            right: Analysis::new(rate),
        }
    }

    /// Encode one hop per channel. Feed a final zero hop to emit trailing overlap.
    pub fn encode(&mut self, left: &[f64], right: &[f64]) -> Result<Vec<u8>, Error> {
        let hop = usize::from(self.rate.samples_per_channel());
        if left.len() != hop || right.len() != hop {
            return Err(Error::InvalidPcm);
        }
        if left
            .iter()
            .chain(right)
            .any(|sample| !(-1.0..=1.0).contains(sample))
        {
            return Err(Error::InvalidPcm);
        }
        let mut l = [0.0; 256];
        let mut r = [0.0; 256];
        self.left
            .transform(left, &mut l[..hop])
            .map_err(|_| Error::InvalidPcm)?;
        self.right
            .transform(right, &mut r[..hop])
            .map_err(|_| Error::InvalidPcm)?;

        // Shared indices let the right channel use zero scale factor deltas.
        // The 330 kbps profile codes ten bands so the base precision fits its smaller frame.
        let (bands, units) = if self.quality == Quality::Kbps330 {
            (10, 24)
        } else {
            (12, UNITS)
        };
        let mut indices = [0; UNITS];
        let mut start = 0;
        for (width, index) in unit_widths().zip(&mut indices[..units]) {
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
        let allocation = allocate(&indices[..units], payload_bytes * 8)?;

        let header = Header::new(self.rate, Channels::Stereo, payload_bytes as u16, 0)
            .map_err(|_| Error::BitBudget)?;
        let mut bits = BitWriter {
            bytes: header.bytes().to_vec(),
            used: 0,
        };
        bits.write(bands - 2, 4);
        bits.write(0, 1); // No band extension.
        bits.write(0, 2); // Gradient mode zero.
        bits.write(allocation.split.into(), 6);
        bits.write(allocation.split.saturating_sub(1).into(), 6);
        bits.write(allocation.lower_offset.into(), 5);
        bits.write(allocation.upper_offset.into(), 5);
        bits.write(units as u32, 5);

        bits.write(1, 1);
        bits.write(3, 2); // Raw five-bit scale factors on the left.
        for &index in &indices[..units] {
            bits.write(u32::from(index), 5);
        }
        bits.write_spectrum(&l, &allocation.widths[..units]);

        bits.write(1, 1);
        bits.write(0, 2); // Two-bit delta alphabet on the right.
        bits.write(0, units as u8); // A zero delta is a single zero bit.
        bits.write_spectrum(&r, &allocation.widths[..units]);
        bits.bytes.resize(frame_bytes, 0x01);
        Ok(bits.bytes)
    }
}

struct Allocation {
    lower_offset: u8,
    upper_offset: u8,
    split: u8,
    widths: [u8; UNITS],
}

fn allocate(indices: &[u8], budget: usize) -> Result<Allocation, Error> {
    // The lowest effective word length is three bits per bin after the
    // one-bit precision adjustment, so this mode needs no vector codes.
    let width = |index: u8, offset: u8| index.saturating_sub(offset).max(1) + 2;
    let header_bits = 34 + 2 * 3 + indices.len() * (5 + 1);
    let (offset, mut widths, mut spare) = (17..=31)
        .find_map(|offset| {
            let mut widths = [0; UNITS];
            for (slot, &index) in widths.iter_mut().zip(indices) {
                *slot = width(index, offset);
            }
            let spectral_bits: usize = unit_widths()
                .zip(widths)
                .map(|(bins, bits)| bins * usize::from(bits))
                .sum();
            budget
                .checked_sub(header_bits + 2 * spectral_bits)
                .map(|spare| (offset, widths, spare))
        })
        .ok_or(Error::BitBudget)?;
    let mut split = 0;
    if offset > 17 {
        for ((width_bits, &index), bins) in widths.iter_mut().zip(indices).zip(unit_widths()) {
            let relaxed = width(index, offset - 1);
            let extra = 2 * bins * usize::from(relaxed - *width_bits);
            if extra > spare {
                break;
            }
            spare -= extra;
            *width_bits = relaxed;
            split += 1;
        }
    }
    Ok(Allocation {
        lower_offset: offset - u8::from(split != 0),
        upper_offset: offset,
        split,
        widths,
    })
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

    fn write_spectrum(&mut self, bins: &[f64], widths: &[u8]) {
        let mut start = 0;
        for (unit, &bits) in unit_widths().zip(widths) {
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

#[cfg(test)]
mod tests {
    use super::{UNITS, allocate};

    #[test]
    fn uses_frame_padding_budget_for_additional_low_frequency_precision() {
        let allocation = allocate(&[27; UNITS], 217 * 8).unwrap();
        assert_eq!(allocation.lower_offset, 22);
        assert_eq!(allocation.upper_offset, 23);
        assert_eq!(allocation.split, 1);
        assert_eq!(allocation.widths[0], 7);
        assert_eq!(allocation.widths[1..], [6; UNITS - 1]);
    }
}
