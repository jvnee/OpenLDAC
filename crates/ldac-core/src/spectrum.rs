//! LDAC spectral normalization in quantization units.

use crate::Rate;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    BlockSize,
    NonFiniteCoefficient,
}

/// Normalize one channel's MDCT bins and write one scale factor index per unit.
/// The caller supplies 26 indices for 128 bins or 34 indices for 256 bins.
pub fn normalize(rate: Rate, bins: &mut [f64], indices: &mut [u8]) -> Result<(), Error> {
    let samples = usize::from(rate.samples_per_channel());
    let units = if samples == 128 { 26 } else { 34 };
    if bins.len() != samples || indices.len() != units {
        return Err(Error::BlockSize);
    }
    if bins.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFiniteCoefficient);
    }

    let mut position = 0;
    for (width, id) in unit_widths().zip(indices) {
        let unit = &mut bins[position..position + width];
        position += width;
        let peak = unit.iter().fold(0.0_f64, |peak, bin| peak.max(bin.abs()));
        *id = scale_factor_index(peak);
        apply_scale(unit, *id);
    }
    Ok(())
}

pub(crate) fn unit_widths() -> impl Iterator<Item = usize> {
    [2; 8]
        .into_iter()
        .chain([4; 12])
        .chain([8; 4])
        .chain([16; 10])
}

pub(crate) fn scale_factor_index(peak: f64) -> u8 {
    // LDAC's scale is based on signed 16-bit PCM units. The MDCT takes
    // full scale as 1.0, so the exponent includes 15 bits of PCM scaling.
    let exponent = ((peak.to_bits() >> 52) & 0x7ff) as i32 - 1023;
    (exponent + 31).clamp(0, 31) as u8
}

pub(crate) fn apply_scale(unit: &mut [f64], id: u8) {
    if id == 0 {
        unit.fill(0.0);
        unit[0] = -0.75;
    } else {
        let inverse = 2.0_f64.powi(30 - i32::from(id));
        for bin in unit {
            *bin *= inverse;
        }
    }
}
