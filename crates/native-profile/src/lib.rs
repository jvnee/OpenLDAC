//! LDAC over a Windows-managed Classic Bluetooth link.

use std::io;

pub mod playback;

use bt_avdtp::{
    Source, Stage,
    a2dp::{RTP_AND_LDAC_HEADER_LEN, RtpStream, ldac_stereo},
};
use ldac_core::{
    Channels, Rate,
    encode::{Quality, Stereo},
};

#[cfg(windows)]
pub mod windows;

const MIN_L2CAP_MTU: u16 = 48;
const MAX_L2CAP_MTU: u16 = 895;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Channel {
    Signalling,
    Media,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChannelMtu {
    pub send: u16,
    pub receive: u16,
}

pub trait L2capLink {
    fn open(&mut self, channel: Channel) -> io::Result<ChannelMtu>;
    fn send(&mut self, channel: Channel, packet: &[u8]) -> io::Result<()>;
    fn receive(&mut self, channel: Channel, packet: &mut [u8]) -> io::Result<usize>;
    fn poll_signalling(&mut self, packet: &mut [u8]) -> io::Result<Option<usize>>;
    /// Closing signalling also closes any media channel.
    fn close(&mut self, channel: Channel) -> io::Result<()>;
}

pub struct LdacSession<T: L2capLink> {
    link: T,
    source: Source,
    media_mtu: u16,
    rate: Rate,
    encoder: Stereo,
    rtp: RtpStream,
    signalling_open: bool,
}

impl<T: L2capLink> LdacSession<T> {
    pub fn connect(link: T, rate: Rate, quality: Quality) -> io::Result<Self> {
        let mut session = Self::prepare(link, rate, quality)?;
        session.start()?;
        Ok(session)
    }

    pub fn prepare(link: T, rate: Rate, quality: Quality) -> io::Result<Self> {
        let mut session = Self {
            link,
            source: Source::new(1).map_err(protocol_error)?,
            media_mtu: 0,
            rate,
            encoder: Stereo::new(rate, quality),
            rtp: RtpStream::new(0, 0, 1),
            signalling_open: false,
        };
        let signal = session.link.open(Channel::Signalling)?;
        session.signalling_open = true;
        validate_mtu(signal)?;
        session.configure(quality)?;
        Ok(session)
    }

    fn configure(&mut self, quality: Quality) -> io::Result<()> {
        let request = self.source.discover().map_err(protocol_error)?;
        let mut reply = [0; MAX_L2CAP_MTU as usize];
        let length = self.exchange(&request, &mut reply)?;
        let sinks = self
            .source
            .discovered(&reply[..length])
            .map_err(protocol_error)?;

        for sink in sinks {
            let request = self.source.get_capabilities(sink).map_err(protocol_error)?;
            let length = self.exchange(&request, &mut reply)?;
            let capabilities = match self.source.capabilities(&reply[..length]) {
                Ok(capabilities) => capabilities,
                Err(bt_avdtp::Error::Rejected(_)) => continue,
                Err(error) => return Err(protocol_error(error)),
            };
            let Ok(codec) = ldac_stereo(&capabilities, self.rate.hertz()) else {
                continue;
            };
            let request = self
                .source
                .set_configuration(sink, &codec)
                .map_err(protocol_error)?;
            self.acknowledge(&request, &mut reply)?;
            let request = self.source.open().map_err(protocol_error)?;
            self.acknowledge(&request, &mut reply)?;
            let media = self.link.open(Channel::Media)?;
            validate_mtu(media)?;
            self.media_mtu = media.send;
            if quality.frame_bytes() + RTP_AND_LDAC_HEADER_LEN > usize::from(self.media_mtu) {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "the media MTU cannot fit the requested LDAC mode",
                ));
            }
            self.source.media_connected().map_err(protocol_error)?;
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "the headset did not advertise LDAC stereo at {} Hz",
                self.rate.hertz()
            ),
        ))
    }

    fn exchange(&mut self, request: &[u8], reply: &mut [u8]) -> io::Result<usize> {
        self.link.send(Channel::Signalling, request)?;
        for _ in 0..8 {
            let length = self
                .link
                .receive(Channel::Signalling, reply)
                .map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        format!("AVDTP signal {:#04x} response: {error}", request[1]),
                    )
                })?;
            if length < 2 || length > reply.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid AVDTP response length",
                ));
            }
            if reply[0] & 3 != 0 && reply[0] >> 4 == request[0] >> 4 && reply[1] == request[1] {
                return Ok(length);
            }
            self.answer_stream_command(&reply[..length])?;
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "no matching AVDTP response",
        ))
    }

    fn acknowledge(&mut self, request: &[u8], reply: &mut [u8]) -> io::Result<()> {
        let length = self.exchange(request, reply)?;
        self.source
            .acknowledge(&reply[..length])
            .map_err(protocol_error)
    }

    pub fn start(&mut self) -> io::Result<()> {
        let request = self.source.start().map_err(protocol_error)?;
        self.acknowledge(&request, &mut [0; MAX_L2CAP_MTU as usize])
    }

    pub fn suspend(&mut self) -> io::Result<()> {
        let request = self.source.suspend().map_err(protocol_error)?;
        self.acknowledge(&request, &mut [0; MAX_L2CAP_MTU as usize])
    }

    pub fn is_streaming(&self) -> bool {
        self.source.stage() == Stage::Streaming
    }

    pub fn frames_per_packet(&self, quality: Quality) -> usize {
        (usize::from(self.media_mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN)
            / quality.frame_bytes())
        .clamp(1, 2)
    }

    pub fn maximum_quality(&self) -> Quality {
        [Quality::Kbps990, Quality::Kbps660, Quality::Kbps330]
            .into_iter()
            .find(|quality| {
                quality.frame_bytes() + RTP_AND_LDAC_HEADER_LEN <= usize::from(self.media_mtu)
            })
            .expect("configuration checked that at least the lowest quality fits")
    }

    pub fn poll_control(&mut self) -> io::Result<()> {
        let mut reply = [0; MAX_L2CAP_MTU as usize];
        if let Some(length) = self.link.poll_signalling(&mut reply)? {
            let packet = reply.get(..length).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "invalid AVDTP response length")
            })?;
            self.answer_stream_command(packet)?;
        }
        Ok(())
    }

    fn answer_stream_command(&mut self, packet: &[u8]) -> io::Result<()> {
        if let Some(answer) = self
            .source
            .answer_stream_command(packet)
            .map_err(protocol_error)?
        {
            self.link.send(Channel::Signalling, &answer)?;
        }
        Ok(())
    }

    pub fn send_pcm(&mut self, frames: &[[f64; 2]]) -> io::Result<()> {
        if !self.is_streaming() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the LDAC stream is suspended",
            ));
        }
        let hop = usize::from(self.rate.samples_per_channel());
        if frames.len() != hop {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid LDAC PCM hop size",
            ));
        }
        let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
        for (index, &[l, r]) in frames.iter().enumerate() {
            left[index] = l;
            right[index] = r;
        }
        let encoded = self
            .encoder
            .encode(&left[..hop], &right[..hop])
            .map_err(protocol_error)?;
        self.send_encoded(&encoded)
    }

    /// Send validated encoder output produced on the capture thread.
    pub fn send_encoded(&mut self, encoded: &[u8]) -> io::Result<()> {
        if !self.is_streaming() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the LDAC stream is suspended",
            ));
        }
        let packet = self
            .rtp
            .ldac_transport_packet(encoded, self.rate, Channels::Stereo, self.media_mtu)
            .map_err(protocol_error)?;
        self.link.send(Channel::Media, &packet)
    }

    pub fn close(mut self) -> io::Result<()> {
        let result = self
            .source
            .close()
            .map_err(protocol_error)
            .and_then(|request| self.acknowledge(&request, &mut [0; MAX_L2CAP_MTU as usize]));
        let closed = self.link.close(Channel::Signalling);
        self.signalling_open = false;
        result.and(closed)
    }
}

impl<T: L2capLink> Drop for LdacSession<T> {
    fn drop(&mut self) {
        if self.signalling_open {
            let _ = self.link.close(Channel::Signalling);
        }
    }
}

fn validate_mtu(mtu: ChannelMtu) -> io::Result<()> {
    if [mtu.send, mtu.receive]
        .into_iter()
        .all(|value| (MIN_L2CAP_MTU..=MAX_L2CAP_MTU).contains(&value))
    {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "driver returned an unsupported L2CAP MTU",
        ))
    }
}

fn protocol_error(error: impl std::fmt::Debug) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{error:?}"))
}
