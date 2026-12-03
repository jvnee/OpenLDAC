//! LDAC over a Windows-managed Classic Bluetooth link.

use std::io;

pub mod playback;

use bt_avdtp::{
    Source, Stage,
    a2dp::{FixedCodec, RTP_AND_LDAC_HEADER_LEN, RtpStream, SbcConfig, SbcOptions, ldac_stereo},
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

pub struct AudioSession<T: L2capLink> {
    link: T,
    source: Source,
    media_mtu: u16,
    sent_media_packets: u64,
    rate: Rate,
    encoder: Stereo,
    rtp: RtpStream,
    signalling_open: bool,
    sbc_options: Option<SbcOptions>,
    sbc: Option<SbcConfig>,
    sbc_negotiated_max: u8,
    sbc_xq: bool,
    aac: Option<bt_avdtp::aac::AacConfig>,
    aac_requested: bool,
    aac_maximum: u32,
    aac_config_interval: u8,
    aac_complete_only: bool,
    aptx: Option<bool>,
    lhdc_requested: bool,
    lhdc: Option<bt_avdtp::lhdc::LhdcV5Config>,
}
pub type LdacSession<T> = AudioSession<T>;

impl<T: L2capLink> AudioSession<T> {
    pub fn connect(link: T, rate: Rate, quality: Quality) -> io::Result<Self> {
        let mut session = Self::prepare(link, rate, quality)?;
        session.start()?;
        Ok(session)
    }

    pub fn prepare(link: T, rate: Rate, quality: Quality) -> io::Result<Self> {
        Self::prepare_inner(link, rate, quality, None, false, 0, None, false)
    }
    pub fn prepare_sbc(link: T, options: SbcOptions) -> io::Result<Self> {
        Self::prepare_inner(
            link,
            Rate::Hz48000,
            Quality::Kbps330,
            Some(options),
            false,
            0,
            None,
            false,
        )
    }
    pub fn prepare_sbc_xq(link: T, options: SbcOptions) -> io::Result<Self> {
        Self::prepare_inner(
            link,
            Rate::Hz48000,
            Quality::Kbps330,
            Some(options),
            true,
            0,
            None,
            false,
        )
    }
    pub fn prepare_aac(link: T) -> io::Result<Self> {
        Self::prepare_aac_with_ceiling(link, 320_000)
    }
    pub fn prepare_aac_with_ceiling(link: T, maximum: u32) -> io::Result<Self> {
        if ![96_000, 128_000, 160_000, 192_000, 256_000, 320_000].contains(&maximum) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported local AAC rate",
            ));
        }
        Self::prepare_inner(
            link,
            Rate::Hz48000,
            Quality::Kbps330,
            None,
            false,
            maximum,
            None,
            false,
        )
    }
    pub fn prepare_aptx(link: T, hd: bool) -> io::Result<Self> {
        Self::prepare_inner(
            link,
            Rate::Hz48000,
            Quality::Kbps330,
            None,
            false,
            0,
            Some(hd),
            false,
        )
    }
    pub fn prepare_lhdcv5(link: T) -> io::Result<Self> {
        Self::prepare_inner(
            link,
            Rate::Hz48000,
            Quality::Kbps330,
            None,
            false,
            0,
            None,
            true,
        )
    }
    pub fn lhdc_config(&self) -> Option<bt_avdtp::lhdc::LhdcV5Config> {
        self.lhdc
    }
    pub fn fixed_config(&self) -> Option<FixedCodec> {
        self.sbc
            .map(FixedCodec::Sbc)
            .or_else(|| self.aptx.map(|hd| FixedCodec::Aptx { hd }))
            .or_else(|| self.lhdc.map(FixedCodec::LhdcV5))
    }
    fn media_header_len(&self) -> usize {
        if self.lhdc_requested {
            return 14;
        }
        match self.aptx {
            Some(false) => 0,
            Some(true) => 12,
            None => RTP_AND_LDAC_HEADER_LEN,
        }
    }
    pub fn aac_config(&self) -> Option<bt_avdtp::aac::AacConfig> {
        self.aac
    }
    /// Native playback sends complete, peak-limited AAC access units.
    pub fn require_complete_aac_frames(&mut self) {
        self.aac_complete_only = true;
    }
    pub fn media_mtu(&self) -> u16 {
        self.media_mtu
    }
    /// Completed transport sends, including every fragment of an AAC access unit.
    pub fn sent_media_packets(&self) -> u64 {
        self.sent_media_packets
    }
    /// Set the transport clock when replaying a fixture or recovering dropped source frames.
    pub fn set_transport_timestamp(&mut self, timestamp: u32) {
        self.rtp.set_timestamp(timestamp);
    }
    pub fn sbc_config(&self) -> Option<SbcConfig> {
        self.sbc
    }
    pub fn sbc_for_quality(&self, quality: Quality) -> Option<SbcConfig> {
        self.sbc.map(|config| {
            config.with_bitpool(match quality {
                Quality::Kbps990 => {
                    if self.sbc_xq {
                        38
                    } else {
                        51
                    }
                }
                Quality::Kbps660 => 27,
                Quality::Kbps330 => 2,
            })
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn prepare_inner(
        link: T,
        rate: Rate,
        quality: Quality,
        sbc_options: Option<SbcOptions>,
        sbc_xq: bool,
        aac_maximum: u32,
        aptx: Option<bool>,
        lhdc_requested: bool,
    ) -> io::Result<Self> {
        let mut session = Self {
            link,
            source: Source::new(1).map_err(protocol_error)?,
            media_mtu: 0,
            sent_media_packets: 0,
            rate,
            encoder: Stereo::new(rate, quality),
            rtp: RtpStream::new(0, 0, 1),
            signalling_open: false,
            sbc_options,
            sbc: None,
            sbc_negotiated_max: 0,
            sbc_xq,
            aac: None,
            aac_requested: aac_maximum != 0,
            aac_maximum,
            aac_config_interval: 0,
            aac_complete_only: false,
            aptx,
            lhdc_requested,
            lhdc: None,
        };
        if lhdc_requested {
            session
                .source
                .advertise_codec(&bt_avdtp::lhdc::LhdcV5Config::local_capability())
                .map_err(protocol_error)?;
        }
        if let Some(hd) = aptx {
            session
                .source
                .advertise_codec(&FixedCodec::Aptx { hd }.capability())
                .map_err(protocol_error)?;
        }
        if sbc_options.is_some() {
            session
                .source
                .advertise_codec(&[0, 0, if sbc_xq { 0x14 } else { 0x11 }, 0x15, 2, 53])
                .map_err(protocol_error)?;
        }
        if aac_maximum != 0 {
            session
                .source
                .advertise_codec(&[
                    0,
                    2,
                    0xc0,
                    0,
                    0x84,
                    (aac_maximum >> 16) as u8,
                    (aac_maximum >> 8) as u8,
                    aac_maximum as u8,
                ])
                .map_err(protocol_error)?;
        }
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
            let codec = if let Some(options) = self.sbc_options {
                let Ok(config) = SbcConfig::select_with(&capabilities, self.sbc_xq, options) else {
                    continue;
                };
                self.sbc = Some(config);
                let capability = config.configuration_capability();
                self.sbc_negotiated_max = capability[5];
                capability.to_vec()
            } else if let Some(hd) = self.aptx {
                let Ok(config) = FixedCodec::select_aptx(&capabilities, hd) else {
                    continue;
                };
                config.capability()
            } else if self.lhdc_requested {
                let Ok(config) = bt_avdtp::lhdc::LhdcV5Config::select(&capabilities) else {
                    continue;
                };
                self.lhdc = Some(config);
                config.capability().to_vec()
            } else if self.aac_requested {
                let Ok(config) =
                    bt_avdtp::aac::AacConfig::select_with_ceiling(&capabilities, self.aac_maximum)
                else {
                    continue;
                };
                self.aac = Some(config);
                config.capability().to_vec()
            } else {
                let Ok(codec) = ldac_stereo(&capabilities, self.rate.hertz()) else {
                    continue;
                };
                codec.to_vec()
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
            if self.lhdc_requested && self.media_mtu < bt_avdtp::lhdc::LhdcV5Config::MIN_MEDIA_MTU {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "LHDC V5 requires a media MTU of at least 314 bytes",
                ));
            }
            if let Some(config) = self.sbc {
                self.sbc = Some(
                    config
                        .fit_payload(
                            usize::from(self.media_mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN),
                        )
                        .map_err(protocol_error)?,
                );
            }
            let frame_bytes = self
                .fixed_config()
                .map_or(quality.frame_bytes(), |config| config.frame_bytes());
            if self.aac.is_none()
                && frame_bytes + self.media_header_len() > usize::from(self.media_mtu)
            {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "the media MTU cannot fit the requested codec frame",
                ));
            }
            self.source.media_connected().map_err(protocol_error)?;
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "the headset did not advertise {} stereo at {} Hz",
                if self.aac_requested {
                    "AAC-LC"
                } else if self.lhdc_requested {
                    "LHDC V5"
                } else if let Some(hd) = self.aptx {
                    if hd { "aptX HD" } else { "aptX" }
                } else if self.sbc_options.is_some() {
                    "SBC"
                } else {
                    "LDAC"
                },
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
        self.acknowledge(&request, &mut [0; MAX_L2CAP_MTU as usize])?;
        self.aac_config_interval = 0;
        Ok(())
    }

    pub fn suspend(&mut self) -> io::Result<()> {
        let request = self.source.suspend().map_err(protocol_error)?;
        self.acknowledge(&request, &mut [0; MAX_L2CAP_MTU as usize])
    }

    pub fn is_streaming(&self) -> bool {
        self.source.stage() == Stage::Streaming
    }

    pub fn frames_per_packet(&self, quality: Quality) -> usize {
        if self.aac.is_some() {
            return 1;
        }
        (usize::from(self.media_mtu).saturating_sub(self.media_header_len())
            / self
                .sbc_for_quality(quality)
                .map(FixedCodec::Sbc)
                .or_else(|| self.fixed_config())
                .map_or(quality.frame_bytes(), |config| config.frame_bytes()))
        .clamp(1, 2)
    }
    pub fn can_batch(&self, bytes: usize) -> bool {
        self.aac.is_none() && bytes + self.media_header_len() <= usize::from(self.media_mtu)
    }
    pub fn sbc_payload_capacity(&self) -> usize {
        usize::from(self.media_mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN)
    }
    pub fn sbc_needs_range_change(&self, settings: playback::Settings) -> bool {
        self.sbc.is_some_and(|config| {
            settings.sbc_override
                && config
                    .with_override(true)
                    .with_bitpool(settings.sbc_bitpool().unwrap_or(0))
                    .bitpool()
                    > self.sbc_negotiated_max
        })
    }
    pub fn set_sbc_override(&mut self, enabled: bool) -> io::Result<()> {
        if let Some(config) = self.sbc {
            self.sbc = Some(
                config
                    .with_override(enabled)
                    .fit_payload(self.sbc_payload_capacity())
                    .map_err(protocol_error)?,
            );
        }
        Ok(())
    }

    pub fn maximum_quality(&self) -> Quality {
        if self.fixed_config().is_some() || self.aac.is_some() {
            return Quality::Kbps990;
        } // SBC tiers are clamped by its fitted bitpool range.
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
        let was_streaming = self.is_streaming();
        if let Some(answer) = self
            .source
            .answer_stream_command(packet)
            .map_err(protocol_error)?
        {
            self.link.send(Channel::Signalling, &answer)?;
        }
        if !was_streaming && self.is_streaming() {
            self.aac_config_interval = 0;
        }
        Ok(())
    }

    pub fn send_pcm(&mut self, frames: &[[f64; 2]]) -> io::Result<()> {
        if self.fixed_config().is_some() || self.aac.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "use encoded codec frames",
            ));
        }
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
        self.send_at_quality(encoded, None)
    }
    pub fn send_at_quality(&mut self, encoded: &[u8], _quality: Option<Quality>) -> io::Result<()> {
        if !self.is_streaming() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the LDAC stream is suspended",
            ));
        }
        if let Some(config) = self.aac {
            let element = if self.aac_config_interval == 0 {
                config.latm(encoded)
            } else {
                config.latm_reusing_config(encoded)
            }
            .map_err(protocol_error)?;
            if self.aac_complete_only && element.len() + 12 > usize::from(self.media_mtu) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "AAC frame exceeds the complete media packet budget",
                ));
            }
            for packet in self
                .rtp
                .aac_packets(&element, self.media_mtu)
                .map_err(protocol_error)?
            {
                self.link.send(Channel::Media, &packet)?;
                self.sent_media_packets = self.sent_media_packets.saturating_add(1);
            }
            self.aac_config_interval = self.aac_config_interval.wrapping_add(1) & 127;
            return Ok(());
        }
        let packet = if let Some(base) = self.sbc {
            let pool = *encoded.get(2).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "missing SBC frame header")
            })?;
            let config = base.with_bitpool(pool);
            if config.bitpool() != pool {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "SBC frame exceeds the negotiated range",
                ));
            }
            let count = encoded.len() / config.frame_bytes();
            if encoded
                .chunks(config.frame_bytes())
                .any(|frame| frame.get(2) != Some(&pool))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "mixed SBC bitpools in one packet",
                ));
            }
            self.rtp
                .fixed_packet(
                    FixedCodec::Sbc(config),
                    encoded,
                    (count * config.samples_per_frame()) as u32,
                    self.media_mtu,
                )
                .map_err(protocol_error)?
        } else if let Some(config) = self.lhdc {
            let samples = u32::from(config.frame_count(encoded).map_err(protocol_error)?) * 240;
            self.rtp
                .fixed_packet(FixedCodec::LhdcV5(config), encoded, samples, self.media_mtu)
                .map_err(protocol_error)?
        } else if let Some(hd) = self.aptx {
            let codec = FixedCodec::Aptx { hd };
            self.rtp
                .fixed_packet(
                    codec,
                    encoded,
                    (encoded.len() / codec.frame_bytes() * 128) as u32,
                    self.media_mtu,
                )
                .map_err(protocol_error)?
        } else {
            self.rtp
                .ldac_transport_packet(encoded, self.rate, Channels::Stereo, self.media_mtu)
                .map_err(protocol_error)?
        };
        self.link.send(Channel::Media, &packet)?;
        self.sent_media_packets = self.sent_media_packets.saturating_add(1);
        Ok(())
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

impl<T: L2capLink> Drop for AudioSession<T> {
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
