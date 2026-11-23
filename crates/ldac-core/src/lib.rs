#![forbid(unsafe_code)]

//! LDAC framing and spectral analysis primitives.

pub mod encode;
pub mod mdct;
pub mod spectrum;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum Rate {
    Hz44100 = 0,
    Hz48000 = 1,
    Hz88200 = 2,
    Hz96000 = 3,
}

impl Rate {
    pub const fn from_hertz(rate: u32) -> Option<Self> {
        match rate {
            44_100 => Some(Self::Hz44100),
            48_000 => Some(Self::Hz48000),
            88_200 => Some(Self::Hz88200),
            96_000 => Some(Self::Hz96000),
            _ => None,
        }
    }

    pub const fn hertz(self) -> u32 {
        match self {
            Self::Hz44100 => 44_100,
            Self::Hz48000 => 48_000,
            Self::Hz88200 => 88_200,
            Self::Hz96000 => 96_000,
        }
    }

    pub const fn samples_per_channel(self) -> u16 {
        match self {
            Self::Hz44100 | Self::Hz48000 => 128,
            Self::Hz88200 | Self::Hz96000 => 256,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum Channels {
    Mono = 0,
    Dual = 1,
    Stereo = 2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Truncated,
    Sync,
    Rate,
    Channels,
    Length,
    Status,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Header {
    rate: Rate,
    channels: Channels,
    payload_bytes: u16,
    frame_status: u8,
}

impl Header {
    pub const SIZE: usize = 3;
    pub const SYNC: u8 = 0xaa;

    pub fn new(
        rate: Rate,
        channels: Channels,
        payload_bytes: u16,
        frame_status: u8,
    ) -> Result<Self, Error> {
        let length_range = match channels {
            Channels::Mono => 11..=256,
            Channels::Dual | Channels::Stereo => 22..=512,
        };
        if !length_range.contains(&payload_bytes) {
            return Err(Error::Length);
        }
        if frame_status > 3 {
            return Err(Error::Status);
        }
        Ok(Self {
            rate,
            channels,
            payload_bytes,
            frame_status,
        })
    }

    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        let [sync, high, low, ..] = data else {
            return Err(Error::Truncated);
        };
        if *sync != Self::SYNC {
            return Err(Error::Sync);
        }
        let fields = u16::from_be_bytes([*high, *low]);
        let rate = match fields >> 13 {
            0 => Rate::Hz44100,
            1 => Rate::Hz48000,
            2 => Rate::Hz88200,
            3 => Rate::Hz96000,
            _ => return Err(Error::Rate),
        };
        let channels = match (fields >> 11) & 3 {
            0 => Channels::Mono,
            1 => Channels::Dual,
            2 => Channels::Stereo,
            _ => return Err(Error::Channels),
        };
        Self::new(
            rate,
            channels,
            ((fields >> 2) & 0x01ff) + 1,
            (fields & 3) as u8,
        )
    }

    pub fn bytes(self) -> [u8; Self::SIZE] {
        let fields = (self.rate as u16) << 13
            | (self.channels as u16) << 11
            | (self.payload_bytes - 1) << 2
            | u16::from(self.frame_status);
        let [high, low] = fields.to_be_bytes();
        [Self::SYNC, high, low]
    }

    pub fn rate(self) -> Rate {
        self.rate
    }
    pub fn channels(self) -> Channels {
        self.channels
    }
    pub fn frame_status(self) -> u8 {
        self.frame_status
    }
    pub fn payload_bytes(self) -> usize {
        usize::from(self.payload_bytes)
    }
}

pub struct Frame<'a> {
    pub header: Header,
    pub payload: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn read(data: &'a [u8]) -> Result<(Self, &'a [u8]), Error> {
        let header = Header::parse(data)?;
        let (payload, next) = data[Header::SIZE..]
            .split_at_checked(header.payload_bytes())
            .ok_or(Error::Truncated)?;
        Ok((Self { header, payload }, next))
    }
}
