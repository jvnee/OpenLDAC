//! Stereo PCM input for the Windows playback pipeline.

#[cfg(windows)]
pub mod aac_encoder;
#[cfg(windows)]
pub mod fdk_aac_encoder;
#[cfg(windows)]
pub mod fixed_encoder;
#[cfg(windows)]
pub mod lhdc_v5_encoder;
#[cfg(windows)]
pub mod loopback;
#[cfg(windows)]
pub mod sony_ldac_encoder;

pub mod capture_timeline;
pub mod playback_buffer;
pub mod voice_preview;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PcmFormat {
    Signed16,
    Signed24,
    Signed32,
    Float32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PcmDepth {
    Bits16 = 16,
    Bits24 = 24,
    Bits32 = 32,
}

impl PcmDepth {
    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits {
            16 => Some(Self::Bits16),
            24 => Some(Self::Bits24),
            32 => Some(Self::Bits32),
            _ => None,
        }
    }

    pub const fn bits(self) -> u8 {
        self as u8
    }

    /// Round a normalized sample to the signed PCM grid used before encoding.
    pub fn quantize(self, sample: f64) -> f64 {
        let scale = f64::from(1_u32 << (self.bits() - 1));
        (sample * scale).round().clamp(-scale, scale - 1.0) / scale
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PartialFrame;

impl PcmFormat {
    pub const fn frame_bytes(self) -> usize {
        match self {
            Self::Signed16 => 4,
            Self::Signed24 => 6,
            Self::Signed32 | Self::Float32 => 8,
        }
    }

    pub fn frames(self, pcm: &[u8]) -> Result<impl Iterator<Item = [f64; 2]> + '_, PartialFrame> {
        let chunks = pcm.chunks_exact(self.frame_bytes());
        if !chunks.remainder().is_empty() {
            return Err(PartialFrame);
        }
        Ok(chunks.map(move |frame| match self {
            Self::Signed16 => [
                f64::from(i16::from_le_bytes([frame[0], frame[1]])) / 32768.0,
                f64::from(i16::from_le_bytes([frame[2], frame[3]])) / 32768.0,
            ],
            Self::Signed24 => [
                sample32([0, frame[0], frame[1], frame[2]]),
                sample32([0, frame[3], frame[4], frame[5]]),
            ],
            Self::Signed32 => [
                sample32([frame[0], frame[1], frame[2], frame[3]]),
                sample32([frame[4], frame[5], frame[6], frame[7]]),
            ],
            Self::Float32 => [
                sample([frame[0], frame[1], frame[2], frame[3]]),
                sample([frame[4], frame[5], frame[6], frame[7]]),
            ],
        }))
    }
}

fn sample32(bytes: [u8; 4]) -> f64 {
    f64::from(i32::from_le_bytes(bytes)) / 2_147_483_648.0
}

fn sample(bytes: [u8; 4]) -> f64 {
    let value = f32::from_le_bytes(bytes);
    if value.is_finite() {
        f64::from(value.clamp(-1.0, 1.0))
    } else {
        0.0
    }
}
