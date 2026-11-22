//! Stereo PCM input for the Windows playback pipeline.

#[cfg(windows)]
pub mod loopback;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PcmFormat {
    Signed16,
    Float32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PartialFrame;

impl PcmFormat {
    pub const fn frame_bytes(self) -> usize {
        match self {
            Self::Signed16 => 4,
            Self::Float32 => 8,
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
            Self::Float32 => [
                sample([frame[0], frame[1], frame[2], frame[3]]),
                sample([frame[4], frame[5], frame[6], frame[7]]),
            ],
        }))
    }
}

fn sample(bytes: [u8; 4]) -> f64 {
    let value = f32::from_le_bytes(bytes);
    if value.is_finite() {
        f64::from(value.clamp(-1.0, 1.0))
    } else {
        0.0
    }
}
