use super::{Capability, Error, MEDIA_CODEC, MEDIA_TRANSPORT};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Allocation {
    Loudness,
    Snr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SbcOptions {
    pub blocks: u8,
    pub subbands: u8,
    pub allocation: Allocation,
    pub bitpool: u8,
    pub override_maximum: bool,
}

impl Default for SbcOptions {
    fn default() -> Self {
        Self {
            blocks: 16,
            subbands: 8,
            allocation: Allocation::Loudness,
            bitpool: 51,
            override_maximum: false,
        }
    }
}

impl SbcOptions {
    pub fn from_control(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace().skip(3);
        if fields.next()? != "sbc" {
            return None;
        }
        let options = Self {
            blocks: fields.next()?.parse().ok()?,
            subbands: fields.next()?.parse().ok()?,
            allocation: match fields.next()? {
                "loudness" => Allocation::Loudness,
                "snr" => Allocation::Snr,
                _ => return None,
            },
            bitpool: fields.next()?.parse().ok()?,
            override_maximum: match fields.next()? {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        };
        (fields.next().is_none() && options.shape().is_ok()).then_some(options)
    }

    fn shape(self) -> Result<u8, Error> {
        let blocks = match self.blocks {
            4 => 0x80,
            8 => 0x40,
            12 => 0x20,
            16 => 0x10,
            _ => return Err(Error::Malformed),
        };
        let subbands = match self.subbands {
            4 => 8,
            8 => 4,
            _ => return Err(Error::Malformed),
        };
        if !(2..=250).contains(&self.bitpool) {
            return Err(Error::Malformed);
        }
        Ok(blocks
            | subbands
            | match self.allocation {
                Allocation::Loudness => 1,
                Allocation::Snr => 2,
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SbcConfig {
    mode: u8,
    bitpool: u8,
    xq: bool,
    options: SbcOptions,
    minimum: u8,
    maximum: u8,
    advertised_maximum: u8,
}

impl SbcConfig {
    pub fn select(capabilities: &[Capability<'_>], xq: bool) -> Result<Self, Error> {
        let options = SbcOptions {
            bitpool: if xq { 38 } else { 51 },
            ..SbcOptions::default()
        };
        let mut config = Self::select_with(capabilities, xq, options)?;
        if xq && config.bitpool != 38 {
            return Err(Error::UnsupportedCodec);
        }
        if !xq && config.mode == 4 {
            config.bitpool = config.bitpool.min(25).max(config.minimum);
        }
        // The legacy automatic fallback has a fixed bitpool. Explicit SBC settings negotiate a range.
        config.minimum = config.bitpool;
        config.maximum = config.bitpool;
        Ok(config)
    }

    pub fn select_with(
        capabilities: &[Capability<'_>],
        xq: bool,
        options: SbcOptions,
    ) -> Result<Self, Error> {
        let shape = options.shape()?;
        if !capabilities
            .iter()
            .any(|cap| cap.category == MEDIA_TRANSPORT && cap.bytes.is_empty())
        {
            return Err(Error::UnsupportedCodec);
        }
        for cap in capabilities
            .iter()
            .filter(|cap| cap.category == MEDIA_CODEC)
        {
            let [0, 0, modes, supported, minimum, maximum] = cap.bytes else {
                continue;
            };
            if modes & 0x10 == 0 || supported & shape != shape || maximum < minimum {
                continue;
            }
            let choices: &[u8] = if xq { &[4] } else { &[1, 2, 4] };
            let Some(mode) = choices.iter().copied().find(|mode| modes & mode != 0) else {
                continue;
            };
            let legal = (if mode == 4 {
                16 * u16::from(options.subbands)
            } else {
                32 * u16::from(options.subbands)
            })
            .min(250) as u8;
            let low = (*minimum).max(2);
            let high = if options.override_maximum {
                legal
            } else {
                (*maximum).min(legal)
            };
            if low > high {
                continue;
            }
            return Ok(Self {
                mode,
                bitpool: options.bitpool.clamp(low, high),
                xq,
                options,
                minimum: low,
                maximum: high,
                advertised_maximum: *maximum,
            });
        }
        Err(Error::UnsupportedCodec)
    }

    pub fn capability(self) -> [u8; 6] {
        [
            0,
            0,
            0x10 | self.mode,
            self.options.shape().expect("validated SBC shape"),
            self.minimum,
            // Keep signalling acceptable to the sink. The explicit override is
            // applied to the bitpool in media frames, which carry their own value.
            self.maximum.min(self.advertised_maximum),
        ]
    }
    /// An explicit native override asks the receiver to accept the wider range.
    /// Sending larger frames without this agreement can leave strict receivers silent.
    pub fn configuration_capability(self) -> [u8; 6] {
        let mut capability = self.capability();
        if self.options.override_maximum {
            capability[5] = self.bitpool.max(capability[5]).min(self.maximum);
        }
        capability
    }
    pub fn encoder_mode(self) -> u8 {
        match self.mode {
            4 => 1,
            2 => 2,
            _ => 3,
        }
    }
    pub fn bitpool(self) -> u8 {
        self.bitpool
    }
    pub fn minimum_bitpool(self) -> u8 {
        self.minimum
    }
    pub fn maximum_bitpool(self) -> u8 {
        self.maximum
    }
    pub fn advertised_maximum(self) -> u8 {
        self.advertised_maximum
    }
    pub fn blocks(self) -> u8 {
        self.options.blocks
    }
    pub fn subbands(self) -> u8 {
        self.options.subbands
    }
    pub fn allocation(self) -> Allocation {
        self.options.allocation
    }
    pub fn samples_per_frame(self) -> usize {
        usize::from(self.blocks()) * usize::from(self.subbands())
    }
    pub fn with_bitpool(mut self, bitpool: u8) -> Self {
        self.bitpool = bitpool.clamp(self.minimum, self.maximum);
        self
    }
    /// Override affects media-frame bitpool only; it does not change the negotiated shape.
    pub fn with_override(mut self, enabled: bool) -> Self {
        self.options.override_maximum = enabled;
        let legal = if self.mode == 4 {
            16 * u16::from(self.subbands())
        } else {
            32 * u16::from(self.subbands())
        }
        .min(250) as u8;
        self.maximum = if enabled {
            legal
        } else {
            self.advertised_maximum.min(legal)
        };
        self.bitpool = self.bitpool.clamp(self.minimum, self.maximum);
        self
    }
    pub fn fit_payload(mut self, bytes: usize) -> Result<Self, Error> {
        while self.with_bitpool(self.maximum).frame_bytes() > bytes {
            if self.maximum == self.minimum {
                return Err(Error::UnsupportedCodec);
            }
            self.maximum -= 1;
        }
        self.bitpool = self.bitpool.min(self.maximum);
        Ok(self)
    }
    pub fn frame_bytes(self) -> usize {
        let channels = 2;
        let scale_bits = 4 * usize::from(self.subbands()) * channels;
        let audio_bits = usize::from(self.blocks())
            * usize::from(self.bitpool)
            * if self.mode == 4 { 2 } else { 1 };
        4 + scale_bits / 8
            + (audio_bits
                + if self.mode == 1 {
                    usize::from(self.subbands())
                } else {
                    0
                })
            .div_ceil(8)
    }
    pub fn name(self) -> &'static str {
        if self.xq { "SBC-XQ" } else { "SBC" }
    }
}
