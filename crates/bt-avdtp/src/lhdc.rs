//! Experimental LHDC V5: version 1, 48 kHz stereo, 5 ms lossy frames.
use crate::a2dp::MediaError;
use crate::{Capability, Error, MEDIA_CODEC, MEDIA_TRANSPORT};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LhdcV5Config {
    bits: u8,
}
impl LhdcV5Config {
    pub const SAMPLES: usize = 240;
    pub const MIN_MEDIA_MTU: u16 = 314;
    pub const fn local_capability() -> [u8; 13] {
        [0, 0xff, 0x3a, 5, 0, 0, 0x35, 0x4c, 0x10, 0x16, 0x11, 0, 0]
    }
    pub fn select(caps: &[Capability<'_>]) -> Result<Self, Error> {
        if !caps
            .iter()
            .any(|c| c.category == MEDIA_TRANSPORT && c.bytes.is_empty())
        {
            return Err(Error::UnsupportedCodec);
        }
        let local = Self::local_capability();
        for cap in caps.iter().filter(|c| c.category == MEDIA_CODEC) {
            let b = cap.bytes;
            if b.len() != 13
                || b[..8] != local[..8]
                || b[8] & 0x10 == 0
                || b[8] & !0x35 != 0
                || b[9] & 8 != 0
                || b[10] & 0x11 != 0x11
                || b[10] & 0xe0 != 0
                || b[12] & 0x7f != 0
            {
                continue;
            }
            let bits = if b[9] & 2 != 0 {
                24
            } else if b[9] & 4 != 0 {
                16
            } else {
                continue;
            };
            return Ok(Self { bits });
        }
        Err(Error::UnsupportedCodec)
    }
    pub const fn bits(self) -> u8 {
        self.bits
    }
    pub const fn bitrate(self) -> u32 {
        400_000
    }
    pub const fn frame_bytes(self) -> usize {
        252
    }
    pub fn capability(self) -> [u8; 13] {
        let mut bytes = Self::local_capability();
        bytes[9] = 0xd0 | if self.bits == 24 { 2 } else { 4 };
        bytes
    }
    pub fn frame_count(self, mut encoded: &[u8]) -> Result<u8, MediaError> {
        let mut count = 0_u8;
        while !encoded.is_empty() {
            if encoded.len() < 2 || count == 63 {
                return Err(MediaError::Frames);
            }
            let per_channel = usize::from(u16::from_le_bytes([encoded[0], encoded[1]]) & 0x3ff);
            let size = 2 + 2 * per_channel;
            if per_channel == 0 || size > self.frame_bytes() || size > encoded.len() {
                return Err(MediaError::Frames);
            }
            encoded = &encoded[size..];
            count += 1;
        }
        if count == 0 {
            Err(MediaError::Frames)
        } else {
            Ok(count)
        }
    }
}
