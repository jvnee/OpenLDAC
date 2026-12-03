use bt_avdtp::a2dp::RTP_AND_LDAC_HEADER_LEN;
use ldac_core::encode::Quality;
// USB AVDTP orchestration shared by the live wire and deterministic scripted peers.
use bt_avdtp::{
    Capability, Source,
    a2dp::{FixedCodec, OpusVariant, SbcConfig, SbcOptions, ldac_stereo},
};
use bt_l2cap::{AVDTP_PSM, Channel, Frame};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub enum CodecChoice {
    Auto,
    Ldac,
    Sbc,
    SbcXq,
    Aptx,
    AptxHd,
    Opus,
    OpusPipeWire,
    LhdcV5,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub sink: u8,
    pub codec: Option<FixedCodec>,
    capability: Vec<u8>,
    rank: u8,
}

pub fn candidates(
    choice: CodecChoice,
    sink: u8,
    caps: &[Capability<'_>],
    rate: u32,
    sbc_options: Option<SbcOptions>,
    (has_sbc, has_aptx): (bool, bool),
) -> Vec<Candidate> {
    let mut result = Vec::new();
    if matches!(choice, CodecChoice::Auto | CodecChoice::Ldac) {
        if let Ok(capability) = ldac_stereo(caps, rate) {
            result.push(Candidate {
                sink,
                codec: None,
                capability: capability.to_vec(),
                rank: 0,
            });
        }
    }
    let fixed = match choice {
        CodecChoice::Auto => vec![
            (
                1,
                has_aptx
                    .then(|| FixedCodec::select_aptx(caps, true).ok())
                    .flatten(),
            ),
            (
                2,
                has_aptx
                    .then(|| FixedCodec::select_aptx(caps, false).ok())
                    .flatten(),
            ),
            (
                3,
                has_sbc
                    .then(|| SbcConfig::select(caps, false).ok().map(FixedCodec::Sbc))
                    .flatten(),
            ),
        ],
        CodecChoice::Sbc | CodecChoice::SbcXq => vec![(
            0,
            sbc_options
                .map_or_else(
                    || SbcConfig::select(caps, matches!(choice, CodecChoice::SbcXq)),
                    |options| {
                        SbcConfig::select_with(caps, matches!(choice, CodecChoice::SbcXq), options)
                    },
                )
                .ok()
                .map(FixedCodec::Sbc),
        )],
        CodecChoice::Aptx | CodecChoice::AptxHd => vec![(
            0,
            FixedCodec::select_aptx(caps, matches!(choice, CodecChoice::AptxHd)).ok(),
        )],
        CodecChoice::Opus | CodecChoice::OpusPipeWire => vec![(
            0,
            FixedCodec::select_opus(
                caps,
                if matches!(choice, CodecChoice::Opus) {
                    OpusVariant::Android
                } else {
                    OpusVariant::PipeWire
                },
            )
            .ok(),
        )],
        CodecChoice::LhdcV5 => vec![(
            0,
            bt_avdtp::lhdc::LhdcV5Config::select(caps)
                .ok()
                .map(FixedCodec::LhdcV5),
        )],
        CodecChoice::Ldac => vec![],
    };
    result.extend(fixed.into_iter().filter_map(|(rank, codec)| {
        codec.map(|codec| Candidate {
            sink,
            codec: Some(codec),
            capability: match codec {
                FixedCodec::Sbc(config) => config.configuration_capability().to_vec(),
                _ => codec.capability(),
            },
            rank,
        })
    }));
    result
}

pub fn media_payload_limit(codec: Option<FixedCodec>, mtu: u16) -> usize {
    usize::from(mtu).saturating_sub(match codec {
        Some(FixedCodec::Aptx { hd: false }) => 0,
        Some(FixedCodec::Aptx { hd: true }) => 12,
        Some(FixedCodec::LhdcV5(_)) => 14,
        _ => RTP_AND_LDAC_HEADER_LEN,
    })
}

pub fn highest_quality(payload_limit: usize) -> Option<Quality> {
    [Quality::Kbps990, Quality::Kbps660, Quality::Kbps330]
        .into_iter()
        .find(|quality| quality.frame_bytes() <= payload_limit)
}

pub fn validate_live(
    mut codec: Option<FixedCodec>,
    quality: Quality,
    can_reduce: bool,
    mtu: u16,
) -> Option<(u16, Option<FixedCodec>, Quality)> {
    let budget = media_payload_limit(codec, mtu);
    if matches!(codec, Some(FixedCodec::LhdcV5(_)))
        && mtu < bt_avdtp::lhdc::LhdcV5Config::MIN_MEDIA_MTU
    {
        return None;
    }
    if let Some(FixedCodec::Sbc(config)) = codec {
        codec = Some(FixedCodec::Sbc(config.fit_payload(budget).ok()?));
    }
    if codec.is_some_and(|codec| codec.frame_bytes() > budget) {
        return None;
    }
    let quality = if codec.is_some() || quality.frame_bytes() <= budget {
        quality
    } else if can_reduce {
        highest_quality(budget)?
    } else {
        return None;
    };
    Some((mtu, codec, quality))
}

pub trait Wire {
    fn send(&mut self, frame: &[u8]) -> Result<(), String>;
    fn receive(&mut self, deadline: Instant) -> Result<Vec<u8>, String>;
}

pub struct Signalling<'a, W: Wire>(pub &'a mut W);

fn description<E: std::fmt::Debug>(context: &'static str) -> impl FnOnce(E) -> String {
    move |error| format!("{context}: {error:?}")
}

impl<W: Wire> Signalling<'_, W> {
    pub fn open_channel(
        &mut self,
        cid: u16,
        first_id: u8,
        control: Option<(&mut Channel, &mut Source)>,
    ) -> Result<Channel, String> {
        let mut channel = Channel::new(AVDTP_PSM, cid, 672, first_id)
            .map_err(description("Create L2CAP channel"))?;
        self.0.send(
            &channel
                .connect()
                .map_err(description("Open L2CAP channel"))?,
        )?;
        println!("Sent L2CAP Connection Request for local CID 0x{cid:04x}.");
        let mut control = control;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !channel.is_open() {
            let packet = self.0.receive(deadline)?;
            let frame = Frame::parse(&packet).map_err(description("Parse L2CAP frame"))?;
            if frame.cid == 1 {
                if let Some((control, _)) = control.as_mut() {
                    self.signalling(control, Some(&mut channel), &packet)?;
                } else {
                    self.signalling(&mut channel, None, &packet)?;
                }
            } else if let Some((control, source)) = control.as_mut() {
                self.route(source, control, None, &packet)?;
            }
        }
        println!(
            "L2CAP channel 0x{cid:04x} opened (remote MTU {}).",
            channel.remote_mtu().unwrap_or_default()
        );
        Ok(channel)
    }

    pub fn signalling(
        &mut self,
        channel: &mut Channel,
        additional: Option<&mut Channel>,
        packet: &[u8],
    ) -> Result<(), String> {
        let frame = Frame::parse(packet).map_err(description("Inspect L2CAP signalling"))?;
        let _ = frame;
        for reply in channel
            .on_signalling(packet)
            .map_err(description("Process L2CAP signalling"))?
        {
            self.0.send(&reply)?;
        }
        if let Some(additional) = additional {
            for reply in additional
                .on_additional_signalling(packet)
                .map_err(description("Process media channel signalling"))?
            {
                self.0.send(&reply)?;
            }
        }
        Ok(())
    }

    pub fn exchange(
        &mut self,
        source: &mut Source,
        channel: &mut Channel,
        mut additional: Option<&mut Channel>,
        request: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.0.send(
            &channel
                .send(request)
                .map_err(description("Build AVDTP L2CAP frame"))?,
        )?;
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let packet = self.0.receive(deadline)?;
            if let Some(reply) = self.route(source, channel, additional.as_deref_mut(), &packet)? {
                if matches!(&reply[..], [header, signal, ..]
                    if header & 3 != 0 && header >> 4 == request[0] >> 4 && *signal == request[1])
                {
                    return Ok(reply);
                }
            }
        }
    }
    /// Only negotiation failures can advance to another candidate. Playback begins after this returns.
    pub fn select<T>(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        mut candidates: Vec<Candidate>,
        mut validate: impl FnMut(Option<FixedCodec>, u16) -> Option<T>,
    ) -> Result<Option<(Channel, T)>, String> {
        candidates.sort_by_key(|candidate| candidate.rank);
        for candidate in candidates {
            let configure = source
                .set_configuration(candidate.sink, &candidate.capability)
                .map_err(description("Build AVDTP codec configuration"))?;
            if let Some(prepared) = self.prepare(source, control, &configure, |mtu| {
                validate(candidate.codec, mtu)
            })? {
                return Ok(Some(prepared));
            }
        }
        Ok(None)
    }

    pub fn prepare<T>(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        configure: &[u8],
        validate: impl FnOnce(u16) -> Option<T>,
    ) -> Result<Option<(Channel, T)>, String> {
        let response = self.exchange(source, control, None, configure)?;
        match source.acknowledge(&response) {
            Ok(()) => (),
            Err(bt_avdtp::Error::Rejected(_)) => return Ok(None),
            Err(error) => return Err(description("Set AVDTP configuration")(error)),
        }
        let open = source.open().map_err(description("Build AVDTP Open"))?;
        let response = self.exchange(source, control, None, &open)?;
        match source.acknowledge(&response) {
            Ok(()) => (),
            Err(bt_avdtp::Error::Rejected(_)) => {
                self.abort(source, control, None)?;
                return Ok(None);
            }
            Err(error) => return Err(description("Open AVDTP stream")(error)),
        }
        let mut media = self.open_channel(0x41, 16, Some((control, source)))?;
        source
            .media_connected()
            .map_err(description("Register AVDTP media channel"))?;
        let mtu = media
            .remote_mtu()
            .ok_or("Missing peer media MTU.")?
            .min(675);
        let Some(settings) = validate(mtu) else {
            let close = source
                .close()
                .map_err(description("Build AVDTP cleanup Close"))?;
            let response = self.exchange(source, control, Some(&mut media), &close)?;
            match source.acknowledge(&response) {
                Ok(()) => (),
                Err(bt_avdtp::Error::Rejected(_)) => {
                    self.abort(source, control, Some(&mut media))?
                }
                Err(error) => return Err(description("Close unusable AVDTP stream")(error)),
            }
            self.disconnect(source, control, &mut media)?;
            return Ok(None);
        };
        Ok(Some((media, settings)))
    }

    fn abort(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        media: Option<&mut Channel>,
    ) -> Result<(), String> {
        let request = source
            .abort()
            .map_err(description("Build AVDTP cleanup Abort"))?;
        let response = self.exchange(source, control, media, &request)?;
        source
            .acknowledge(&response)
            .map_err(description("Abort unusable AVDTP configuration"))
    }

    fn disconnect(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        media: &mut Channel,
    ) -> Result<(), String> {
        if !media.is_disconnected() {
            self.0.send(
                &media
                    .disconnect()
                    .map_err(description("Disconnect unusable media channel"))?,
            )?;
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while !media.is_disconnected() {
            let packet = self.0.receive(deadline)?;
            self.route(source, control, Some(media), &packet)?;
        }
        Ok(())
    }

    // All waits use this same router so headset commands cannot starve a transaction.
    pub fn route(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        additional: Option<&mut Channel>,
        packet: &[u8],
    ) -> Result<Option<Vec<u8>>, String> {
        let frame = Frame::parse(packet).map_err(description("Parse L2CAP frame"))?;
        if frame.cid == 1 {
            self.signalling(control, additional, packet)?;
            if !control.is_open() {
                return Err("The AVDTP control channel disconnected.".into());
            }
            return Ok(None);
        }
        let reply = match control.receive(packet) {
            Err(bt_l2cap::Error::Address) => return Ok(None),
            other => other.map_err(description("Read AVDTP signalling"))?,
        };
        if let Some(answer) = source
            .answer_stream_command(reply)
            .map_err(description("Answer peer AVDTP command"))?
        {
            self.0.send(
                &control
                    .send(&answer)
                    .map_err(description("Build AVDTP answer"))?,
            )?;
        }
        Ok(Some(reply.to_vec()))
    }
}
