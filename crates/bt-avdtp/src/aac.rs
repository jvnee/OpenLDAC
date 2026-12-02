//! AAC-LC capability selection and in-band LATM framing (RFC 3016).
use crate::{Capability, Error, MEDIA_CODEC, MEDIA_TRANSPORT};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AacConfig {
    object: u8,
    bitrate: u32,
}
impl AacConfig {
    pub fn select(capabilities: &[Capability<'_>]) -> Result<Self, Error> {
        Self::select_with_ceiling(capabilities, 320_000)
    }
    pub fn select_with_ceiling(
        capabilities: &[Capability<'_>],
        local_maximum: u32,
    ) -> Result<Self, Error> {
        if !capabilities
            .iter()
            .any(|c| c.category == MEDIA_TRANSPORT && c.bytes.is_empty())
        {
            return Err(Error::UnsupportedCodec);
        }
        for cap in capabilities.iter().filter(|c| c.category == MEDIA_CODEC) {
            let [0, 2, object, _frequency, channels, high, middle, low] = cap.bytes else {
                continue;
            };
            // 48 kHz, two channels; reserved channel bits must be zero.
            if channels & 0x84 != 0x84 || channels & 3 != 0 {
                continue;
            }
            let object = if object & 0x40 != 0 {
                0x40
            } else if object & 0x80 != 0 {
                0x80
            } else {
                continue;
            };
            let maximum =
                (u32::from(high & 0x7f) << 16) | (u32::from(*middle) << 8) | u32::from(*low);
            // Zero means unspecified. Never exceed an advertised nonzero ceiling.
            let Some(bitrate) = [320_000, 256_000, 192_000, 160_000, 128_000, 96_000]
                .into_iter()
                .find(|r| *r <= local_maximum && (maximum == 0 || *r <= maximum))
            else {
                continue;
            };
            return Ok(Self { object, bitrate });
        }
        Err(Error::UnsupportedCodec)
    }
    pub fn bitrate(self) -> u32 {
        self.bitrate
    }
    pub fn capability(self) -> [u8; 8] {
        [
            0,
            2,
            self.object,
            0,
            0x84,
            (self.bitrate >> 16) as u8,
            (self.bitrate >> 8) as u8,
            self.bitrate as u8,
        ]
    }
    pub fn latm(self, raw: &[u8]) -> Result<Vec<u8>, Error> {
        self.latm_payload(raw, true)
    }
    pub fn latm_reusing_config(self, raw: &[u8]) -> Result<Vec<u8>, Error> {
        self.latm_payload(raw, false)
    }
    fn latm_payload(self, raw: &[u8], include_config: bool) -> Result<Vec<u8>, Error> {
        if raw.is_empty() || raw.len() > 8192 {
            return Err(Error::UnsupportedCodec);
        }
        let mut bits = Bits {
            bytes: Vec::with_capacity(raw.len() + 48),
            count: 0,
        };
        bits.put(u32::from(!include_config), 1); // useSameStreamMux
        if include_config {
            bits.put(0, 1); // audioMuxVersion
            bits.put(1, 1); // allStreamsSameTimeFraming
            bits.put(0, 6); // numSubFrames
            bits.put(0, 4); // numProgram
            bits.put(0, 3); // numLayer
            bits.put(0x1190, 16); // AAC-LC, 48 kHz, stereo, 1024 samples.
            bits.put(0, 3); // frameLengthType
            bits.put(0xff, 8); // latmBufferFullness
            bits.put(0, 1); // otherDataPresent
            bits.put(0, 1); // crcCheckPresent
        }
        let mut remaining = raw.len();
        while remaining >= 255 {
            bits.put(255, 8);
            remaining -= 255;
        }
        bits.put(remaining as u32, 8);
        for &byte in raw {
            bits.put(u32::from(byte), 8);
        }
        Ok(bits.bytes)
    }
}
struct Bits {
    bytes: Vec<u8>,
    count: usize,
}
impl Bits {
    fn put(&mut self, value: u32, width: usize) {
        for shift in (0..width).rev() {
            if self.count % 8 == 0 {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |= (((value >> shift) & 1) as u8) << (7 - self.count % 8);
            self.count += 1;
        }
    }
}
