//! A2DP codec configuration and RTP packetization for already encoded LDAC frames.

use std::time::Duration;

use super::{Capability, Error, MEDIA_CODEC, MEDIA_TRANSPORT};
use ldac_core::{Channels, Frame, Rate};

pub const RTP_AND_LDAC_HEADER_LEN: usize = 13;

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
}

impl RtpStream {
    pub fn new(sequence: u16, timestamp: u32, ssrc: u32) -> Self {
        Self {
            sequence,
            timestamp,
            ssrc,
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
        packet.extend_from_slice(&[0x80, 96]); // RTP version 2, dynamic payload type.
        packet.extend_from_slice(&self.sequence.to_be_bytes());
        packet.extend_from_slice(&self.timestamp.to_be_bytes());
        packet.extend_from_slice(&self.ssrc.to_be_bytes());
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
