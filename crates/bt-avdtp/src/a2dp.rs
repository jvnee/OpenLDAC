//! A2DP codec configuration and RTP packetization for already encoded LDAC frames.

use std::time::Duration;

use super::{Capability, Error, MEDIA_CODEC, MEDIA_TRANSPORT};
use ldac_core::{Channels, Frame, Rate};

pub const RTP_AND_LDAC_HEADER_LEN: usize = 13;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixedCodec {
    Sbc(SbcConfig),
    Aptx { hd: bool },
    Opus(OpusVariant),
    LhdcV5(crate::lhdc::LhdcV5Config),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpusVariant {
    Android,
    PipeWire,
}

impl FixedCodec {
    /// A single 20 ms, 256 kbps CBR stereo stream. Never selects an unadvertised vendor format.
    pub fn select_opus(
        capabilities: &[Capability<'_>],
        variant: OpusVariant,
    ) -> Result<Self, Error> {
        if !capabilities
            .iter()
            .any(|cap| cap.category == MEDIA_TRANSPORT && cap.bytes.is_empty())
        {
            return Err(Error::UnsupportedCodec);
        }
        let codec = Self::Opus(variant);
        let config = codec.capability();
        for cap in capabilities
            .iter()
            .filter(|cap| cap.category == MEDIA_CODEC)
        {
            let bytes = cap.bytes;
            if bytes.len() != config.len() || bytes[..8] != config[..8] {
                continue;
            }
            let supported = match variant {
                OpusVariant::Android => bytes[8] & 0x92 == 0x92,
                OpusVariant::PipeWire => {
                    let limit = u16::from_le_bytes([bytes[15], bytes[16]]);
                    bytes[8] >= 2 && bytes[14] & 8 != 0 && (limit == 0 || limit >= 250)
                }
            };
            if supported {
                return Ok(codec);
            }
        }
        Err(Error::UnsupportedCodec)
    }

    pub fn samples_per_frame(self) -> usize {
        match self {
            Self::Opus(_) => 960,
            Self::LhdcV5(_) => 240,
            Self::Sbc(config) => config.samples_per_frame(),
            _ => 128,
        }
    }

    pub fn bitrate_kbps(self) -> usize {
        if let Self::LhdcV5(config) = self {
            return config.bitrate() as usize / 1000;
        }
        self.frame_bytes() * 8 * 48 / self.samples_per_frame()
    }

    pub fn select_aptx(capabilities: &[Capability<'_>], hd: bool) -> Result<Self, Error> {
        let codec = Self::Aptx { hd };
        let config = codec.capability();
        if capabilities
            .iter()
            .any(|cap| cap.category == MEDIA_TRANSPORT && cap.bytes.is_empty())
            && capabilities.iter().any(|cap| {
                cap.category == MEDIA_CODEC
                    && cap.bytes.len() == config.len()
                    && cap.bytes.starts_with(&config[..8])
                    && cap.bytes[8] & 0x12 == 0x12
            })
        {
            Ok(codec)
        } else {
            Err(Error::UnsupportedCodec)
        }
    }

    pub fn capability(self) -> Vec<u8> {
        match self {
            Self::Sbc(config) => config.capability().to_vec(),
            Self::LhdcV5(config) => config.capability().to_vec(),
            Self::Aptx { hd: false } => vec![0, 0xff, 0x4f, 0, 0, 0, 1, 0, 0x12],
            Self::Aptx { hd: true } => vec![0, 0xff, 0xd7, 0, 0, 0, 0x24, 0, 0x12, 0, 0, 0, 0],
            Self::Opus(OpusVariant::Android) => vec![0, 0xff, 0xe0, 0, 0, 0, 1, 0, 0x92],
            Self::Opus(OpusVariant::PipeWire) => {
                let mut config = vec![0; 26];
                config[..8].copy_from_slice(&[0, 0xff, 0xf1, 5, 0, 0, 5, 0x10]);
                config[8..17].copy_from_slice(&[2, 1, 3, 0, 0, 0, 8, 250, 0]);
                config
            }
        }
    }

    pub fn frame_bytes(self) -> usize {
        match self {
            Self::Sbc(config) => config.frame_bytes(),
            Self::Aptx { hd: false } => 128,
            Self::Aptx { hd: true } => 192,
            Self::Opus(_) => 640,
            Self::LhdcV5(config) => config.frame_bytes(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sbc(config) => config.name(),
            Self::Aptx { hd: false } => "aptX",
            Self::Aptx { hd: true } => "aptX-HD",
            Self::Opus(OpusVariant::Android) => "Opus",
            Self::Opus(OpusVariant::PipeWire) => "Opus-PipeWire",
            Self::LhdcV5(_) => "LHDC-V5",
        }
    }
}

#[path = "sbc.rs"]
mod sbc;
pub use sbc::{Allocation, SbcConfig, SbcOptions};

/// Selects one advertised rate and stereo mode, returning the Media Codec capability bytes.
pub fn ldac_stereo(capabilities: &[Capability<'_>], rate: u32) -> Result<[u8; 10], Error> {
    const SONY_LDAC: [u8; 8] = [0, 0xff, 0x2d, 0x01, 0, 0, 0xaa, 0];
    let rate_bit = match rate {
        44_100 => 0x20,
        48_000 => 0x10,
        88_200 => 0x08,
        96_000 => 0x04,
        _ => return Err(Error::UnsupportedCodec),
    };
    let transport = capabilities
        .iter()
        .any(|cap| cap.category == MEDIA_TRANSPORT && cap.bytes.is_empty());
    let ldac = capabilities.iter().any(|cap| {
        cap.category == MEDIA_CODEC
            && cap.bytes.len() == 10
            && cap.bytes.starts_with(&SONY_LDAC)
            && cap.bytes[8] & rate_bit != 0
            && cap.bytes[9] & 1 != 0
    });
    if !transport || !ldac {
        return Err(Error::UnsupportedCodec);
    }

    let mut chosen = [0; 10];
    chosen[..8].copy_from_slice(&SONY_LDAC);
    chosen[8] = rate_bit;
    chosen[9] = 1;
    Ok(chosen)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaError {
    Frames,
    InvalidFrame(ldac_core::Error),
    Format,
    Mtu,
}

/// A validated stream of raw stereo LDAC frames with a single sample rate.
pub struct LdacClip<'a> {
    rate: Rate,
    frames: Vec<&'a [u8]>,
}

impl<'a> LdacClip<'a> {
    pub fn new(mut data: &'a [u8]) -> Result<Self, MediaError> {
        if data.is_empty() {
            return Err(MediaError::Frames);
        }
        let rate = ldac_core::Header::parse(data)
            .map_err(MediaError::InvalidFrame)?
            .rate();
        let mut frames = Vec::new();
        while !data.is_empty() {
            let (frame, rest) = Frame::read(data).map_err(MediaError::InvalidFrame)?;
            if frame.header.rate() != rate || frame.header.channels() != Channels::Stereo {
                return Err(MediaError::Format);
            }
            frames.push(&data[..data.len() - rest.len()]);
            data = rest;
        }
        Ok(Self { rate, frames })
    }

    pub fn rate(&self) -> Rate {
        self.rate
    }

    pub fn duration(&self) -> Duration {
        self.offset(self.frames.len())
    }

    fn offset(&self, index: usize) -> Duration {
        Duration::from_secs_f64(
            index as f64 * f64::from(self.rate.samples_per_channel())
                / f64::from(self.rate.hertz()),
        )
    }

    /// Batches frames to fit the peer's media MTU and schedules them on the sample clock.
    pub fn packets(
        &self,
        mtu: u16,
    ) -> Result<impl Iterator<Item = Result<(Duration, Vec<u8>), MediaError>> + '_, MediaError>
    {
        let budget = usize::from(mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN);
        if self.frames.iter().any(|frame| frame.len() > budget) {
            return Err(MediaError::Mtu);
        }
        let mut rtp = RtpStream::new(0, 0, 1);
        let mut index = 0;
        Ok(std::iter::from_fn(move || {
            let frames = &self.frames[index..];
            if frames.is_empty() {
                return None;
            }
            let mut bytes = 0;
            let count = frames
                .iter()
                .take(15)
                .take_while(|frame| {
                    bytes += frame.len();
                    bytes <= budget
                })
                .count();
            let offset = self.offset(index);
            index += count;
            Some(
                rtp.ldac_packet(&frames[..count], self.rate.samples_per_channel(), mtu)
                    .map(|packet| (offset, packet)),
            )
        }))
    }
}

pub struct RtpStream {
    sequence: u16,
    timestamp: u32,
    ssrc: u32,
    lhdc_sequence: u8,
}

impl RtpStream {
    /// Fragment one LATM element; fragments share a timestamp and only the last sets M.
    pub fn aac_packets(&mut self, element: &[u8], mtu: u16) -> Result<Vec<Vec<u8>>, MediaError> {
        let capacity = usize::from(mtu)
            .checked_sub(12)
            .filter(|n| *n > 0)
            .ok_or(MediaError::Mtu)?;
        if element.is_empty() || element.len() > 8300 {
            return Err(MediaError::Frames);
        }
        let count = element.len().div_ceil(capacity);
        let mut packets = Vec::with_capacity(count);
        for (index, chunk) in element.chunks(capacity).enumerate() {
            let mut packet = Vec::with_capacity(chunk.len() + 12);
            self.write_header(&mut packet);
            if index + 1 == count {
                packet[1] |= 0x80;
            }
            packet.extend_from_slice(chunk);
            self.sequence = self.sequence.wrapping_add(1);
            packets.push(packet);
        }
        // Use sample-count timestamps, matching Android A2DP AAC sources and
        // the receiver-tested 48 kHz stream, rather than generic RTP's 90 kHz default.
        self.timestamp = self.timestamp.wrapping_add(1024);
        Ok(packets)
    }
    /// Preserve the source clock when an upstream queue drops encoded audio.
    pub fn set_timestamp(&mut self, timestamp: u32) {
        self.timestamp = timestamp;
    }

    pub fn fixed_packet(
        &mut self,
        codec: FixedCodec,
        frames: &[u8],
        samples: u32,
        mtu: u16,
    ) -> Result<Vec<u8>, MediaError> {
        if let FixedCodec::LhdcV5(config) = codec {
            let count = config.frame_count(frames)?;
            if samples != u32::from(count) * 240 {
                return Err(MediaError::Frames);
            }
            if mtu < crate::lhdc::LhdcV5Config::MIN_MEDIA_MTU
                || frames.len() + 14 > usize::from(mtu)
            {
                return Err(MediaError::Mtu);
            }
            let mut packet = Vec::with_capacity(frames.len() + 14);
            self.write_header(&mut packet);
            packet.extend_from_slice(&[count << 2, self.lhdc_sequence]);
            packet.extend_from_slice(frames);
            self.sequence = self.sequence.wrapping_add(1);
            self.lhdc_sequence = self.lhdc_sequence.wrapping_add(1);
            self.timestamp = self.timestamp.wrapping_add(samples);
            return Ok(packet);
        }
        if let FixedCodec::Sbc(config) = codec {
            if frames.len() % config.frame_bytes() != 0
                || samples as usize
                    != frames.len() / config.frame_bytes() * config.samples_per_frame()
            {
                return Err(MediaError::Frames);
            }
            return self.sbc_packet_with_samples(
                frames,
                config.frame_bytes(),
                config.samples_per_frame() as u16,
                mtu,
            );
        }
        if matches!(codec, FixedCodec::Opus(_)) {
            if frames.len() != 640 || samples != 960 {
                return Err(MediaError::Frames);
            }
            if frames.len() + 13 > usize::from(mtu) {
                return Err(MediaError::Mtu);
            }
            let mut packet = Vec::with_capacity(653);
            self.write_header(&mut packet);
            packet.push(1); // One complete unfragmented Opus packet.
            packet.extend_from_slice(frames);
            self.sequence = self.sequence.wrapping_add(1);
            self.timestamp = self.timestamp.wrapping_add(samples);
            return Ok(packet);
        }
        let header = if matches!(codec, FixedCodec::Aptx { hd: true }) {
            12
        } else {
            0
        };
        if frames.is_empty() || frames.len() % codec.frame_bytes() != 0 {
            return Err(MediaError::Frames);
        }
        if frames.len() + header > usize::from(mtu) {
            return Err(MediaError::Mtu);
        }
        let mut packet = Vec::with_capacity(header + frames.len());
        if header != 0 {
            self.write_header(&mut packet);
            self.sequence = self.sequence.wrapping_add(1);
            self.timestamp = self.timestamp.wrapping_add(samples);
        }
        packet.extend_from_slice(frames);
        Ok(packet)
    }

    fn write_header(&self, packet: &mut Vec<u8>) {
        packet.extend_from_slice(&[0x80, 96]);
        packet.extend_from_slice(&self.sequence.to_be_bytes());
        packet.extend_from_slice(&self.timestamp.to_be_bytes());
        packet.extend_from_slice(&self.ssrc.to_be_bytes());
    }
    pub fn new(sequence: u16, timestamp: u32, ssrc: u32) -> Self {
        Self {
            sequence,
            timestamp,
            ssrc,
            lhdc_sequence: 0,
        }
    }

    /// Packetizes a batch of serialized LDAC frames using the negotiated format.
    pub fn ldac_transport_packet(
        &mut self,
        mut stream: &[u8],
        rate: Rate,
        channels: Channels,
        mtu: u16,
    ) -> Result<Vec<u8>, MediaError> {
        if stream.len() > usize::from(mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN) {
            return Err(MediaError::Mtu);
        }
        let mut frames = Vec::new();
        while !stream.is_empty() {
            if frames.len() == 15 {
                return Err(MediaError::Frames);
            }
            let (frame, rest) = Frame::read(stream).map_err(MediaError::InvalidFrame)?;
            if frame.header.rate() != rate || frame.header.channels() != channels {
                return Err(MediaError::Format);
            }
            frames.push(&stream[..stream.len() - rest.len()]);
            stream = rest;
        }
        self.ldac_packet(&frames, rate.samples_per_channel(), mtu)
    }

    pub fn sbc_transport_packet(
        &mut self,
        data: &[u8],
        frame_bytes: usize,
        mtu: u16,
    ) -> Result<Vec<u8>, MediaError> {
        self.sbc_packet_with_samples(data, frame_bytes, 128, mtu)
    }

    fn sbc_packet_with_samples(
        &mut self,
        mut data: &[u8],
        frame_bytes: usize,
        samples: u16,
        mtu: u16,
    ) -> Result<Vec<u8>, MediaError> {
        if frame_bytes == 0
            || data.is_empty()
            || data.len() % frame_bytes != 0
            || data.len() / frame_bytes > 15
        {
            return Err(MediaError::Frames);
        }
        let mut frames = Vec::new();
        while !data.is_empty() {
            let (frame, rest) = data.split_at(frame_bytes);
            if frame.first() != Some(&0x9c) {
                return Err(MediaError::Format);
            }
            frames.push(frame);
            data = rest;
        }
        self.ldac_packet(&frames, samples, mtu)
    }

    /// Packs complete frames with a shared sample count per channel. The MTU excludes the L2CAP header.
    pub fn ldac_packet(
        &mut self,
        frames: &[&[u8]],
        samples_per_frame: u16,
        mtu: u16,
    ) -> Result<Vec<u8>, MediaError> {
        if !(1..=15).contains(&frames.len())
            || samples_per_frame == 0
            || frames.iter().any(|data| data.is_empty())
        {
            return Err(MediaError::Frames);
        }
        let size = frames
            .iter()
            .try_fold(RTP_AND_LDAC_HEADER_LEN, |sum, data| {
                sum.checked_add(data.len())
            })
            .filter(|size| *size <= usize::from(mtu))
            .ok_or(MediaError::Mtu)?;
        let mut packet = Vec::with_capacity(size);
        self.write_header(&mut packet);
        packet.push(frames.len() as u8); // Whole frames, no fragmentation flags.
        for frame in frames {
            packet.extend_from_slice(frame);
        }
        self.sequence = self.sequence.wrapping_add(1);
        self.timestamp = self
            .timestamp
            .wrapping_add(frames.len() as u32 * u32::from(samples_per_frame));
        Ok(packet)
    }
}
