use std::collections::VecDeque;
use std::io;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use bt_avdtp::{
    Source,
    a2dp::{
        FixedCodec, LdacClip, OpusVariant, RTP_AND_LDAC_HEADER_LEN, RtpStream, SbcConfig,
        ldac_stereo,
    },
};
use bt_hci::acl::{AclCredits, AclLink, Error as AclError, UsbAclPackets, fragment};
use bt_hci::adaptive::AdaptiveBitrate;
use bt_hci::inquiry::Address;
use bt_hci::link::{MEDIA_PACKET_TYPES, ReadRssi};
use bt_hci::pairing::{Action, LinkKey, Pairing};
use bt_hci::{BufferSize, EventError, UsbEvents};
use bt_l2cap::{AVDTP_PSM, Channel, Frame};
use ldac_core::{Channels, Rate, encode::Quality};
use windows_sys::Win32::Devices::Usb::{UsbdPipeTypeBulk, WinUsb_ReadPipe, WinUsb_WritePipe};
use windows_sys::Win32::Foundation::ERROR_SEM_TIMEOUT;
use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};

use super::{EventPipe, Interface, TIMEOUT_MS, check, usb_error};

#[path = "loopback_stream.rs"]
mod live_audio;

const POLL_MS: u32 = 100;
const AUTH_ACL_POLL_MS: u32 = 5;
const MEDIA_POLL_MS: u32 = 2;

#[derive(Clone, Copy)]
pub enum CodecChoice {
    Auto,
    Ldac,
    Sbc,
    SbcXq,
    Aptx,
    AptxHd,
    Opus,
    OpusPipeWire,
}

#[derive(Clone, Copy)]
pub enum Playback<'a> {
    Clip(&'a LdacClip<'a>),
    Loopback {
        quality: Quality,
        limit: Option<Duration>,
        stop_file: Option<&'a std::path::Path>,
        bitrate_file: Option<&'a std::path::Path>,
        codec: CodecChoice,
        diagnostics: bool,
    },
}

impl Playback<'_> {
    fn sbc_options(self) -> Option<bt_avdtp::a2dp::SbcOptions> {
        match self {
            Self::Loopback { bitrate_file, .. } => {
                bitrate_file.and_then(live_audio::read_sbc_options)
            }
            _ => None,
        }
    }
    fn codec(self) -> CodecChoice {
        match self {
            Self::Clip(_) => CodecChoice::Ldac,
            Self::Loopback { codec, .. } => codec,
        }
    }
    fn rate(self) -> u32 {
        match self {
            Self::Clip(clip) => clip.rate().hertz(),
            Self::Loopback { .. } => 48_000,
        }
    }
}

impl Session<'_> {
    fn open_channel(
        &mut self,
        cid: u16,
        first_id: u8,
        control: Option<(&mut Channel, &mut Source)>,
    ) -> Result<Channel, String> {
        let mut channel = Channel::new(AVDTP_PSM, cid, 672, first_id)
            .map_err(description("Create L2CAP channel"))?;
        self.send(
            &channel
                .connect()
                .map_err(description("Open L2CAP channel"))?,
        )?;
        println!("Sent L2CAP Connection Request for local CID 0x{cid:04x}.");
        let mut control = control;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !channel.is_open() {
            let packet = self.receive(deadline)?;
            let frame = Frame::parse(&packet).map_err(description("Parse L2CAP frame"))?;
            if frame.cid == 1 {
                if let Some((control, _)) = control.as_mut() {
                    self.signalling(control, Some(&mut channel), &packet)?;
                } else {
                    self.signalling(&mut channel, None, &packet)?;
                }
            } else if let Some((control, source)) = control.as_mut() {
                if let Ok(command) = control.receive(&packet) {
                    if let Some(answer) = source
                        .answer_stream_command(command)
                        .map_err(description("Answer command while opening media"))?
                    {
                        self.send(
                            &control
                                .send(&answer)
                                .map_err(description("Build media-open control answer"))?,
                        )?;
                    }
                }
            }
        }
        println!(
            "L2CAP channel 0x{cid:04x} opened (remote MTU {}).",
            channel.remote_mtu().unwrap_or_default()
        );
        Ok(channel)
    }

    pub(super) fn discover(&mut self, playback: Option<Playback<'_>>) -> Result<(), String> {
        let mut channel = self.open_channel(0x40, 1, None)?;
        let mut source = Source::new(1).map_err(description("Initialize AVDTP source"))?;
        if let Some(playback) = playback {
            let capability = match playback.codec() {
                CodecChoice::Opus => Some(FixedCodec::Opus(OpusVariant::Android).capability()),
                CodecChoice::OpusPipeWire => {
                    Some(FixedCodec::Opus(OpusVariant::PipeWire).capability())
                }
                CodecChoice::Aptx | CodecChoice::AptxHd => Some(
                    FixedCodec::Aptx {
                        hd: matches!(playback.codec(), CodecChoice::AptxHd),
                    }
                    .capability(),
                ),
                CodecChoice::Sbc | CodecChoice::SbcXq => Some(vec![0, 0, 0x17, 0xff, 2, 250]),
                CodecChoice::Auto | CodecChoice::Ldac => None,
            };
            if let Some(capability) = capability {
                source
                    .advertise_codec(&capability)
                    .map_err(description("Advertise source codec"))?;
            }
        }
        let request = source
            .discover()
            .map_err(description("Build AVDTP Discover"))?;
        let response = self.exchange(&mut source, &mut channel, None, &request)?;
        let sinks = source
            .discovered(&response)
            .map_err(description("Parse AVDTP Discover reply"))?;
        println!(
            "AVDTP discovered {} free audio sink endpoint(s).",
            sinks.len()
        );
        let bundle = std::env::current_exe().ok();
        let has_sbc = bundle
            .as_ref()
            .is_some_and(|path| path.with_file_name("openldac-sbc.dll").is_file());
        let has_aptx = bundle
            .as_ref()
            .is_some_and(|path| path.with_file_name("openldac-aptx.dll").is_file());
        let mut fallbacks = Vec::new();
        let mut rejected = false;
        for sink in sinks {
            let request = source
                .get_capabilities(sink)
                .map_err(description("Build AVDTP Get Capabilities"))?;
            let response = self.exchange(&mut source, &mut channel, None, &request)?;
            let caps = match source.capabilities(&response) {
                Ok(caps) => caps,
                Err(bt_avdtp::Error::Rejected(_)) => continue,
                Err(error) => return Err(description("Parse AVDTP capabilities")(error)),
            };
            let ldac_rates: Vec<_> = [44_100, 48_000, 88_200, 96_000]
                .into_iter()
                .filter(|rate| ldac_stereo(&caps, *rate).is_ok())
                .collect();
            if !ldac_rates.is_empty() {
                println!("Audio sink {sink} advertises LDAC stereo at {ldac_rates:?} Hz.");
            }
            if let Some(playback) = playback {
                let selected = match playback.codec() {
                    CodecChoice::Opus | CodecChoice::OpusPipeWire => FixedCodec::select_opus(
                        &caps,
                        if matches!(playback.codec(), CodecChoice::Opus) {
                            OpusVariant::Android
                        } else {
                            OpusVariant::PipeWire
                        },
                    )
                    .ok(),
                    CodecChoice::Sbc | CodecChoice::SbcXq => {
                        let xq = matches!(playback.codec(), CodecChoice::SbcXq);
                        playback
                            .sbc_options()
                            .map_or_else(
                                || SbcConfig::select(&caps, xq),
                                |options| SbcConfig::select_with(&caps, xq, options),
                            )
                            .ok()
                            .map(FixedCodec::Sbc)
                    }
                    CodecChoice::Aptx | CodecChoice::AptxHd => FixedCodec::select_aptx(
                        &caps,
                        matches!(playback.codec(), CodecChoice::AptxHd),
                    )
                    .ok(),
                    CodecChoice::Ldac | CodecChoice::Auto => {
                        if let Ok(codec) = ldac_stereo(&caps, playback.rate()) {
                            let configure = source
                                .set_configuration(sink, &codec)
                                .map_err(description("Build LDAC configuration"))?;
                            if self.play(&mut source, &mut channel, &configure, (playback, None))? {
                                return Ok(());
                            }
                            rejected = true;
                        }
                        if matches!(playback.codec(), CodecChoice::Auto) {
                            let candidates = [
                                has_aptx
                                    .then(|| FixedCodec::select_aptx(&caps, true).ok())
                                    .flatten(),
                                has_aptx
                                    .then(|| FixedCodec::select_aptx(&caps, false).ok())
                                    .flatten(),
                                has_sbc
                                    .then(|| {
                                        SbcConfig::select(&caps, false).ok().map(FixedCodec::Sbc)
                                    })
                                    .flatten(),
                            ];
                            for (rank, codec) in candidates.into_iter().enumerate() {
                                if let Some(codec) = codec {
                                    fallbacks.push((rank, sink, codec));
                                }
                            }
                        }
                        None
                    }
                };
                if let Some(codec) = selected {
                    let configure = source
                        .set_configuration(sink, &codec.capability())
                        .map_err(description("Build AVDTP Set Configuration"))?;
                    if self.play(
                        &mut source,
                        &mut channel,
                        &configure,
                        (playback, Some(codec)),
                    )? {
                        return Ok(());
                    }
                    rejected = true;
                }
            }
        }
        if let Some(playback) = playback {
            fallbacks.sort_by_key(|(rank, _, _)| *rank);
            for (_, sink, codec) in fallbacks {
                let configure = source
                    .set_configuration(sink, &codec.capability())
                    .map_err(description("Build fallback codec configuration"))?;
                if self.play(
                    &mut source,
                    &mut channel,
                    &configure,
                    (playback, Some(codec)),
                )? {
                    return Ok(());
                }
                rejected = true;
            }
            if rejected {
                return Err("The headset rejected the compatible codec configurations. Try another codec or reconnect the headset.".into());
            }
            return Err(format!(
                "No free sink advertised the selected codec at {} Hz.",
                playback.rate()
            ));
        }
        // Disconnecting the ACL link closes all its L2CAP channels.
        Ok(())
    }

    fn play(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        configure: &[u8],
        (playback, sbc): (Playback<'_>, Option<FixedCodec>),
    ) -> Result<bool, String> {
        let _stop = if matches!(
            playback,
            Playback::Loopback {
                stop_file: None,
                ..
            }
        ) {
            Some(ConsoleStop::install()?)
        } else {
            None
        };
        let response = self.exchange(source, control, None, configure)?;
        match source.acknowledge(&response) {
            Ok(()) => (),
            Err(bt_avdtp::Error::Rejected(_)) => return Ok(false),
            Err(error) => return Err(description("Set AVDTP configuration")(error)),
        }
        let open = source.open().map_err(description("Build AVDTP Open"))?;
        let response = self.exchange(source, control, None, &open)?;
        source
            .acknowledge(&response)
            .map_err(description("Open AVDTP stream"))?;
        let mut media = self.open_channel(0x41, 16, Some((control, source)))?;
        source
            .media_connected()
            .map_err(description("Register AVDTP media channel"))?;
        let peer_mtu = media.remote_mtu().ok_or("Missing peer media MTU.")?;
        let mtu = peer_mtu.min(675);
        match playback {
            Playback::Clip(clip) => self.play_clip(source, control, &mut media, mtu, clip)?,
            Playback::Loopback {
                quality,
                limit,
                stop_file,
                bitrate_file,
                diagnostics,
                ..
            } => {
                if diagnostics {
                    println!(
                        "OPENLDAC_DIAG media peer_mtu={peer_mtu} used_mtu={mtu} requested_acl_packet_mask=0x{MEDIA_PACKET_TYPES:04x} actual_packet_types=unavailable retransmissions=unavailable"
                    );
                }
                let result = (|| {
                    self.usb.set_timeout(self.interrupt.id, MEDIA_POLL_MS)?;
                    self.usb.set_timeout(self.bulk_in, MEDIA_POLL_MS)?;
                    self.play_loopback(
                        source,
                        control,
                        &mut media,
                        mtu,
                        (quality, bitrate_file, sbc),
                        (limit, stop_file, diagnostics),
                    )
                })();
                let restore_event = self.usb.set_timeout(self.interrupt.id, POLL_MS);
                let restore_bulk = self.usb.set_timeout(self.bulk_in, POLL_MS);
                result.and(restore_event).and(restore_bulk)?;
            }
        }
        let close = source.close().map_err(description("Build AVDTP Close"))?;
        let response = self.exchange(source, control, Some(&mut media), &close)?;
        source
            .acknowledge(&response)
            .map(|()| true)
            .map_err(description("Close AVDTP stream"))
    }

    fn start_stream(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        media: &mut Channel,
    ) -> Result<(), String> {
        let start = source.start().map_err(description("Build AVDTP Start"))?;
        let response = self.exchange(source, control, Some(media), &start)?;
        source
            .acknowledge(&response)
            .map_err(description("Start AVDTP stream"))
    }

    fn play_clip(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        media: &mut Channel,
        mtu: u16,
        clip: &LdacClip<'_>,
    ) -> Result<(), String> {
        let packets = clip
            .packets(mtu)
            .map_err(description("Fit clip to media MTU"))?;
        self.start_stream(source, control, media)?;
        println!("Headset accepted AVDTP Start. Sending the LDAC clip.");
        let started = Instant::now();
        let mut sent = 0;
        for scheduled in packets {
            let (offset, payload) = scheduled.map_err(description("Packetize LDAC clip"))?;
            wait_for_sample_time(started + offset)?;
            self.send_media(media, &payload)?;
            sent += 1;
        }
        let drain = started + clip.duration() + Duration::from_millis(200);
        std::thread::sleep(drain.saturating_duration_since(Instant::now()));
        println!("Sent {sent} LDAC media packets.");
        Ok(())
    }

    fn play_loopback(
        &mut self,
        source: &mut Source,
        control: &mut Channel,
        media: &mut Channel,
        mtu: u16,
        (quality, bitrate_file, mut sbc): (Quality, Option<&std::path::Path>, Option<FixedCodec>),
        stop: (Option<Duration>, Option<&std::path::Path>, bool),
    ) -> Result<(), String> {
        let payload_limit = usize::from(mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN);
        if let Some(FixedCodec::Sbc(config)) = sbc {
            sbc = Some(FixedCodec::Sbc(
                config
                    .fit_payload(payload_limit)
                    .map_err(description("Limit SBC to the media MTU"))?,
            ));
        }
        if sbc.is_some_and(|codec| codec.frame_bytes() > payload_limit) {
            return Err("The media channel is too small for the selected codec.".into());
        }
        if let Some(FixedCodec::Sbc(config)) = sbc {
            println!(
                "OPENLDAC_SBC {} {} {} {} {} {} {}",
                config.minimum_bitpool(),
                config.maximum_bitpool(),
                config.advertised_maximum(),
                config.blocks(),
                config.subbands(),
                if config.allocation() == bt_avdtp::a2dp::Allocation::Snr {
                    "snr"
                } else {
                    "loudness"
                },
                config.encoder_mode()
            );
        }
        let quality = if sbc.is_some() || quality.frame_bytes() <= payload_limit {
            quality
        } else if bitrate_file.is_some() {
            highest_quality(payload_limit).ok_or("The peer media MTU cannot carry LDAC audio.")?
        } else {
            return Err("The peer media MTU is too small for the selected LDAC bitrate.".into());
        };

        let radio_limit = AtomicU32::new(990);
        std::thread::scope(|scope| {
            let (sender, receiver) = mpsc::sync_channel(10);
            let limit = &radio_limit;
            let worker = scope.spawn(move || {
                live_audio::produce((quality, sbc), payload_limit, bitrate_file, limit, sender)
            });
            let (request, requests) = mpsc::sync_channel(1);
            let (submission, submissions) = mpsc::channel();
            // The scoped worker sends control transfers only. The playback thread keeps
            // exclusive responsibility for events and ACL transfers, and joins before USB closes.
            let usb_handle = self.usb.handle as usize;
            let rssi = ReadRssi(self.handle);
            let radio_worker = scope.spawn(move || {
                while requests.recv().is_ok() {
                    let result =
                        Interface::send_control_command(usb_handle as _, &mut rssi.packet());
                    if submission.send(result).is_err() {
                        break;
                    }
                }
            });
            let radio = RadioControl {
                limit,
                request,
                submissions,
                report_signal: bitrate_file.is_some() || stop.2,
                diagnostics: stop.2,
            };
            let result = (|| {
                let packets = live_audio::EncodedQueue::prime(receiver)?;
                self.start_stream(source, control, media)?;
                println!("Streaming 48 kHz Windows audio. Press Ctrl+C to stop.");
                self.transmit_loopback((source, control), media, (mtu, sbc), stop, packets, &radio)
            })();
            drop(radio);
            let radio_result = radio_worker
                .join()
                .map_err(|_| "The Bluetooth radio monitor panicked.");
            let capture = worker
                .join()
                .map_err(|_| "The Windows audio capture thread panicked.")?;
            capture.and(result).and(radio_result.map_err(String::from))
        })
    }

    fn transmit_loopback(
        &mut self,
        (source, control): (&mut Source, &mut Channel),
        media: &mut Channel,
        (mtu, sbc): (u16, Option<FixedCodec>),
        (limit, stop_file, _): (Option<Duration>, Option<&std::path::Path>, bool),
        mut packets: live_audio::EncodedQueue,
        radio: &RadioControl<'_>,
    ) -> Result<(), String> {
        let _priority = live_audio::AudioPriority::enter();
        let mut rtp = RtpStream::new(0, 0, 1);
        let mut sent = 0;
        let mut active_format = None;
        let mut measured_kbps = None;
        let mut measure_at = Instant::now();
        let mut measured_bytes = 0;
        let started = Instant::now();
        let mut origin = started;
        let mut resyncs = 0;
        let mut max_usb = Duration::ZERO;
        let payload_limit = usize::from(mtu).saturating_sub(RTP_AND_LDAC_HEADER_LEN);
        let maximum_kbps = sbc.map_or_else(
            || highest_quality(payload_limit).map_or(0, |quality| quality.frame_bytes() * 3),
            FixedCodec::bitrate_kbps,
        );
        let mut monitor = LinkMonitor::default();
        let mut next_radio_check = started;
        let mut windows = [(1, started, 0_usize), (10, started, 0_usize)];
        let mut paused = false;
        let result = (|| {
            while !STOP_PLAYBACK.load(Ordering::Relaxed) {
                if stop_file.is_some_and(std::path::Path::exists) {
                    break;
                }
                let now = Instant::now();
                if limit.is_some_and(|limit| now.saturating_duration_since(started) >= limit) {
                    break;
                }
                let batch = packets.next()?;
                let sbc = batch.codec;
                let now = Instant::now();
                let offset = live_audio::sample_offset(batch.first_sample);
                let delay = now.saturating_duration_since(origin + offset);
                if delay >= Duration::from_millis(32) {
                    origin += delay;
                    resyncs += 1;
                }
                std::thread::sleep((origin + offset).saturating_duration_since(now));
                let usb_at = Instant::now();
                if sent % 4 == 0 || source.stage() != bt_avdtp::Stage::Streaming {
                    self.check_events()?;
                    if let Some(packet) = self.read_acl_frame()? {
                        let frame = Frame::parse(&packet)
                            .map_err(description("Read L2CAP during playback"))?;
                        if frame.cid == 1 {
                            self.signalling(control, Some(media), &packet)?;
                        } else if let Ok(command) = control.receive(&packet) {
                            if let Some(answer) = source
                                .answer_stream_command(command)
                                .map_err(description("Answer playback control"))?
                            {
                                self.send(
                                    &control
                                        .send(&answer)
                                        .map_err(description("Build playback control answer"))?,
                                )?;
                            }
                        }
                    }
                }
                if source.stage() != bt_avdtp::Stage::Streaming {
                    if !paused {
                        println!("OPENLDAC_PAUSED");
                    }
                    paused = true;
                    measured_kbps = None;
                    measured_bytes = 0;
                    measure_at = Instant::now();
                    active_format = None;
                    for (_, since, bytes) in &mut windows {
                        *since = measure_at;
                        *bytes = 0;
                    }
                    continue;
                }
                paused = false;
                rtp.set_timestamp(batch.first_sample as u32);
                let payload = match sbc {
                    Some(codec) => rtp.fixed_packet(codec, &batch.bytes, batch.samples as u32, mtu),
                    None => rtp.ldac_transport_packet(
                        &batch.bytes,
                        Rate::Hz48000,
                        Channels::Stereo,
                        mtu,
                    ),
                }
                .map_err(description("Packetize Windows audio"))?;

                self.send_media(media, &payload)?;
                let now = Instant::now();
                if now >= next_radio_check {
                    next_radio_check = now + Duration::from_secs(1);
                    monitor.sample(self, radio, now, batch.adaptive);
                }
                let format = (batch.quality, batch.depth, sbc);
                let settings_changed = active_format != Some(format);
                if radio.diagnostics {
                    let nominal =
                        sbc.map_or(batch.quality.frame_bytes() * 3, FixedCodec::bitrate_kbps);
                    for (seconds, since, bytes) in &mut windows {
                        *bytes += batch.bytes.len();
                        let elapsed = now.duration_since(*since).as_secs_f64();
                        if elapsed >= f64::from(*seconds) {
                            let send_rate = *bytes as f64 * 0.008 / elapsed;
                            println!(
                                "OPENLDAC_DIAG rate window_s={seconds} nominal_kbps={nominal} sent_kbps={send_rate:.1} frames_per_packet={} acl_credits={} acl_completed={} flush_events={}",
                                batch.samples
                                    / sbc.map_or(128, |codec| codec.samples_per_frame() as u64),
                                self.credits.available(),
                                self.credits.completed(),
                                self.flush_events
                            );
                            *since = now;
                            *bytes = 0;
                        }
                    }
                }
                if active_format != Some(format) {
                    measure_at = now;
                    measured_bytes = 0;
                    measured_kbps = None;
                } else {
                    measured_bytes += batch.bytes.len();
                }
                active_format = Some(format);
                let interval = now.duration_since(measure_at).as_secs_f64();
                let measured = interval >= 3.0;
                if measured {
                    measured_kbps = Some((measured_bytes as f64 * 0.008 / interval).round() as u32);
                    measure_at = now;
                    measured_bytes = 0;
                }
                if settings_changed || measured {
                    let codec = sbc.map_or("LDAC", FixedCodec::name);
                    let preset =
                        sbc.map_or(batch.quality.frame_bytes() * 3, FixedCodec::bitrate_kbps);
                    let depth = batch.depth.map_or(0, audio_io::PcmDepth::bits);
                    if let Some(kbps) = measured_kbps {
                        println!(
                            "OPENLDAC_STREAM {codec} 48000 Stereo {preset} {maximum_kbps} {depth} {kbps}"
                        );
                    } else {
                        println!(
                            "OPENLDAC_STREAM {codec} 48000 Stereo {preset} {maximum_kbps} {depth}"
                        );
                    }
                }
                max_usb = max_usb.max(usb_at.elapsed());
                sent += 1;
            }
            Ok::<_, String>(())
        })();
        println!(
            "Sent {sent} media packets with {resyncs} clock resyncs. Longest USB step: {:.1} ms.",
            max_usb.as_secs_f64() * 1000.0
        );
        result
    }

    fn send_media(&mut self, media: &Channel, payload: &[u8]) -> Result<(), String> {
        self.send(
            &media
                .send(payload)
                .map_err(description("Build AVDTP media frame"))?,
        )
    }
}

fn highest_quality(payload_limit: usize) -> Option<Quality> {
    [Quality::Kbps990, Quality::Kbps660, Quality::Kbps330]
        .into_iter()
        .find(|quality| quality.frame_bytes() <= payload_limit)
}

struct RadioControl<'a> {
    limit: &'a AtomicU32,
    request: mpsc::SyncSender<()>,
    submissions: mpsc::Receiver<Result<(), String>>,
    report_signal: bool,
    diagnostics: bool,
}

#[derive(Default)]
struct LinkMonitor {
    policy: AdaptiveBitrate,
    pending: Option<Instant>,
    rssi_unavailable: bool,
    last_signal: Option<i8>,
}

impl LinkMonitor {
    fn sample(
        &mut self,
        session: &mut Session<'_>,
        radio: &RadioControl<'_>,
        now: Instant,
        enabled: bool,
    ) {
        let credit_wait = std::mem::take(&mut session.credit_wait);
        let stalled = credit_wait >= Duration::from_millis(150);
        let previous_ceiling = radio.limit.load(Ordering::Relaxed);
        let signal = session.rssi_report.take();
        if signal.is_some() {
            self.pending = None;
        }
        if let Some(Ok(rssi)) = signal {
            self.last_signal = Some(rssi);
        }
        if matches!(signal, Some(Err(_)))
            || matches!(radio.submissions.try_recv(), Ok(Err(_)))
            || self
                .pending
                .is_some_and(|sent| now.duration_since(sent) >= Duration::from_secs(3))
        {
            self.rssi_unavailable = true;
            self.last_signal = None;
        }
        if !enabled {
            self.policy = AdaptiveBitrate::default();
            radio.limit.store(990, Ordering::Relaxed);
            if !radio.report_signal {
                return;
            }
        }
        if !self.rssi_unavailable && self.pending.is_none() {
            if radio.request.try_send(()).is_ok() {
                self.pending = Some(now);
            } else {
                self.rssi_unavailable = true;
            }
        }
        let weak = stalled || matches!(signal, Some(Ok(rssi)) if rssi < 0);
        if enabled && (weak || signal.is_some() || self.rssi_unavailable) {
            radio
                .limit
                .store(self.policy.observe(weak), Ordering::Relaxed);
        }
        let state = if stalled {
            "congested"
        } else if self.last_signal.is_some_and(|rssi| rssi < 0) {
            "weak"
        } else if self.last_signal.is_some() {
            "good"
        } else if self.rssi_unavailable {
            "congestion-only"
        } else {
            "monitoring"
        };
        if radio.diagnostics {
            let limit = radio.limit.load(Ordering::Relaxed);
            if limit != previous_ceiling {
                let reason = if !enabled {
                    "manual"
                } else if stalled {
                    "acl_credit_wait"
                } else if weak {
                    "rssi_below_golden_range"
                } else {
                    "clear_windows"
                };
                println!(
                    "OPENLDAC_DIAG abr previous_kbps={previous_ceiling} limit_kbps={limit} reason={reason} credit_wait_ms={}",
                    credit_wait.as_millis()
                );
            }
        }
        println!("OPENLDAC_LINK {state}");
    }
}

fn wait_for_sample_time(deadline: Instant) -> Result<(), String> {
    let now = Instant::now();
    if now.saturating_duration_since(deadline) > Duration::from_millis(200) {
        return Err("LDAC playback fell more than 200 ms behind the sample clock.".into());
    }
    std::thread::sleep(deadline.saturating_duration_since(now));
    Ok(())
}

static STOP_PLAYBACK: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn stop_playback(event: u32) -> i32 {
    if matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        STOP_PLAYBACK.store(true, Ordering::Relaxed);
        1
    } else {
        0
    }
}

struct ConsoleStop;

impl ConsoleStop {
    fn install() -> Result<Self, String> {
        STOP_PLAYBACK.store(false, Ordering::Relaxed);
        // The handler is static and only writes to an atomic flag.
        check(
            unsafe { SetConsoleCtrlHandler(Some(stop_playback), 1) },
            "Register playback stop handler",
        )?;
        Ok(Self)
    }
}

impl Drop for ConsoleStop {
    fn drop(&mut self) {
        // Remove the same static handler registered for this playback session.
        unsafe { SetConsoleCtrlHandler(Some(stop_playback), 0) };
    }
}

fn description<E: std::fmt::Debug>(operation: &str) -> impl Fn(E) -> String + '_ {
    move |error| format!("{operation}: {error:?}")
}

pub(super) struct Session<'a> {
    usb: &'a Interface,
    interrupt: &'a EventPipe,
    events: &'a mut UsbEvents,
    handle: u16,
    mtu: u16,
    bulk_in: u8,
    bulk_out: u8,
    bulk_buffer: Vec<u8>,
    interrupt_buffer: Vec<u8>,
    acl_usb: UsbAclPackets,
    acl: AclLink,
    pending_signalling: VecDeque<Vec<u8>>,
    credits: AclCredits,
    rssi_report: Option<Result<i8, EventError>>,
    credit_wait: Duration,
    flush_events: u64,
}

impl<'a> Session<'a> {
    pub(super) fn new(
        usb: &'a Interface,
        interrupt: &'a EventPipe,
        events: &'a mut UsbEvents,
        handle: u16,
        limits: BufferSize,
    ) -> Result<Self, String> {
        let pipes = usb.pipes()?;
        let bulk_in = pipes
            .iter()
            .find(|pipe| pipe.PipeType == UsbdPipeTypeBulk && pipe.PipeId & 0x80 != 0)
            .ok_or("Missing HCI ACL bulk IN endpoint")?;
        let bulk_out = pipes
            .iter()
            .find(|pipe| pipe.PipeType == UsbdPipeTypeBulk && pipe.PipeId & 0x80 == 0)
            .ok_or("Missing HCI ACL bulk OUT endpoint")?;
        if bulk_in.MaximumPacketSize < 4 || bulk_out.MaximumPacketSize < 4 {
            return Err("Invalid HCI ACL USB bulk packet size.".into());
        }
        usb.set_timeout(bulk_in.PipeId, POLL_MS)?;
        usb.set_timeout(bulk_out.PipeId, TIMEOUT_MS)?;
        let session = Self {
            usb,
            interrupt,
            events,
            handle,
            mtu: limits.acl_data_len,
            bulk_in: bulk_in.PipeId,
            bulk_out: bulk_out.PipeId,
            bulk_buffer: vec![0; usize::from(bulk_in.MaximumPacketSize)],
            interrupt_buffer: vec![0; usize::from(interrupt.packet_size)],
            acl_usb: UsbAclPackets::new(),
            acl: AclLink::new(handle).map_err(description("Initialize ACL link"))?,
            pending_signalling: VecDeque::new(),
            credits: AclCredits::new(handle, limits.acl_packets)
                .map_err(description("Initialize ACL flow control"))?,
            rssi_report: None,
            credit_wait: Duration::ZERO,
            flush_events: 0,
        };
        usb.set_timeout(interrupt.id, POLL_MS)?;
        Ok(session)
    }

    fn read_event(&mut self) -> Result<Option<Vec<u8>>, String> {
        let event = self
            .usb
            .read_event(self.interrupt, self.events, &mut self.interrupt_buffer)?;
        if let Some(event) = &event {
            match event.first() {
                Some(5) if event.len() == 6 && event[3..5] == self.handle.to_le_bytes() => {
                    if event[2] == 0 {
                        return Err(format!(
                            "Classic link disconnected (reason 0x{:02x}).",
                            event[5]
                        ));
                    }
                }
                Some(0x10) => {
                    return Err(format!(
                        "Controller reported an HCI Hardware Error: {:02x?}",
                        event.get(2..).unwrap_or_default()
                    ));
                }
                Some(0x0e | 0x0f) => {
                    if let Some(report) = ReadRssi(self.handle).response(event) {
                        self.rssi_report = Some(report);
                    }
                }
                Some(0x11) if event[2..] == self.handle.to_le_bytes() => self.flush_events += 1,
                _ => self
                    .credits
                    .on_event(event)
                    .map_err(description("Update ACL flow control"))?,
            }
        }
        Ok(event)
    }

    pub(super) fn authenticate(
        &mut self,
        address: Address,
        key: Option<LinkKey>,
    ) -> Result<Option<LinkKey>, String> {
        self.usb.set_timeout(self.bulk_in, AUTH_ACL_POLL_MS)?;
        let result = self.authenticate_link(address, key);
        let restore = self.usb.set_timeout(self.bulk_in, POLL_MS);
        let bond = result?;
        restore?;
        Ok(bond)
    }

    fn authenticate_link(
        &mut self,
        address: Address,
        key: Option<LinkKey>,
    ) -> Result<Option<LinkKey>, String> {
        let failure = description("Classic Bluetooth pairing");
        let mut pairing = Pairing::new(address, self.handle, key).map_err(&failure)?;
        self.usb
            .send_command(&mut pairing.start().map_err(&failure)?)?;
        println!("Sent HCI Authentication Requested.");
        let started = Instant::now();
        let deadline = started + Duration::from_secs(55);
        while Instant::now() < deadline {
            if let Some(event) = self.read_event()? {
                println!(
                    "Authentication +{} ms: HCI event 0x{:02x} ({} parameter bytes).",
                    started.elapsed().as_millis(),
                    event[0],
                    event.len() - 2
                );
                if let [0x0f, 4, status, credits, low, high] = event.as_slice() {
                    let opcode = u16::from_le_bytes([*low, *high]);
                    println!(
                        "HCI Command Status for 0x{opcode:04x}: status 0x{status:02x}, {credits} credit(s)."
                    );
                }
                match pairing.receive(&event).map_err(&failure)? {
                    Action::Send(mut command) => {
                        let opcode = u16::from_le_bytes([command[0], command[1]]);
                        println!("Sending authentication HCI command 0x{opcode:04x}.");
                        let sent = self.usb.send_command(&mut command);
                        command.fill(0);
                        sent.map_err(|error| {
                            format!("Authentication HCI command 0x{opcode:04x}: {error}")
                        })?;
                        println!("Sent authentication HCI command 0x{opcode:04x}.");
                    }
                    Action::Confirm => {
                        self.usb
                            .send_command(&mut pairing.confirm(true).map_err(&failure)?)?;
                    }
                    Action::Ready => {
                        self.acl = AclLink::new(self.handle)
                            .map_err(description("Reset ACL frame assembly"))?;
                        return Ok(pairing.take_new_bond());
                    }
                    Action::Ignore => (),
                }
                // Pending authentication events take priority over a bulk read.
                continue;
            }
            if let Some(frame) = self.read_acl_frame()? {
                let packet =
                    Frame::parse(&frame).map_err(description("Inspect early L2CAP frame"))?;
                if packet.cid == 1 {
                    log_signalling("Received before encryption", packet.payload);
                    if packet.is_initial_signalling_request() && self.pending_signalling.len() < 8 {
                        self.pending_signalling.push_back(frame);
                        continue;
                    }
                }
                println!("Discarded inbound ACL data before encryption was verified.");
            }
        }
        Err("Timed out waiting for Classic Bluetooth authentication and encryption.".into())
    }

    fn check_events(&mut self) -> Result<(), String> {
        if matches!(
            self.read_event()?.as_deref(),
            Some([0x16 | 0x17 | 0x31 | 0x33, ..])
        ) {
            return Err(
                "The peer requested Bluetooth authentication before AVDTP discovery.".into(),
            );
        }
        Ok(())
    }

    fn send(&mut self, frame: &[u8]) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        for mut packet in
            fragment(self.handle, frame, self.mtu).map_err(description("Fragment ACL packet"))?
        {
            if self.credits.available() == 0 {
                let waiting = Instant::now();
                while self.credits.available() == 0 {
                    if Instant::now() >= deadline {
                        return Err(
                            "Timed out waiting for a controller ACL transmit credit.".into()
                        );
                    }
                    self.check_events()?;
                }
                self.credit_wait += waiting.elapsed();
            }
            let mut written = 0;
            // The packet buffer stays live through the synchronous bulk transfer.
            check(
                unsafe {
                    WinUsb_WritePipe(
                        self.usb.handle,
                        self.bulk_out,
                        packet.as_mut_ptr(),
                        packet.len() as u32,
                        &mut written,
                        null(),
                    )
                },
                "Write HCI ACL data",
            )?;
            if written as usize != packet.len() {
                return Err("Short HCI ACL bulk write.".into());
            }
            self.credits
                .sent()
                .map_err(description("Spend ACL transmit credit"))?;
        }
        Ok(())
    }

    fn receive(&mut self, deadline: Instant) -> Result<Vec<u8>, String> {
        if let Some(frame) = self.pending_signalling.pop_front() {
            return Ok(frame);
        }
        while Instant::now() < deadline {
            self.check_events()?;
            if let Some(frame) = self.read_acl_frame()? {
                return Ok(frame);
            }
        }
        Err("Timed out waiting for L2CAP data.".into())
    }

    fn read_acl_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        let Some(packet) = self.read_acl_packet()? else {
            return Ok(None);
        };
        match self.acl.receive(&packet) {
            Err(AclError::UnexpectedContinuation) => {
                println!("Discarded ACL continuation without an L2CAP start.");
                Ok(None)
            }
            other => other.map_err(description("Reassemble L2CAP frame")),
        }
    }

    fn read_acl_packet(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut received = 0;
        // Read at most one bulk USB packet to avoid waiting for a short transfer terminator.
        let success = unsafe {
            WinUsb_ReadPipe(
                self.usb.handle,
                self.bulk_in,
                self.bulk_buffer.as_mut_ptr(),
                self.bulk_buffer.len() as u32,
                &mut received,
                null(),
            )
        };
        if success == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_SEM_TIMEOUT as i32) {
                return Ok(None);
            }
            return Err(usb_error("Read HCI ACL data", error));
        }
        let chunk = self
            .bulk_buffer
            .get(..received as usize)
            .ok_or("WinUSB returned too many ACL bytes")?;
        self.acl_usb
            .receive(chunk)
            .map_err(description("Assemble USB ACL packet"))
    }

    fn signalling(
        &mut self,
        channel: &mut Channel,
        additional: Option<&mut Channel>,
        packet: &[u8],
    ) -> Result<(), String> {
        let frame = Frame::parse(packet).map_err(description("Inspect L2CAP signalling"))?;
        log_signalling("Received", frame.payload);
        for reply in channel
            .on_signalling(packet)
            .map_err(description("Process L2CAP signalling"))?
        {
            log_signalling("Sending", &reply[4..]);
            self.send(&reply)?;
        }
        if let Some(additional) = additional {
            for reply in additional
                .on_additional_signalling(packet)
                .map_err(description("Process media channel signalling"))?
            {
                log_signalling("Sending", &reply[4..]);
                self.send(&reply)?;
            }
        }
        Ok(())
    }

    fn exchange(
        &mut self,
        source: &mut Source,
        channel: &mut Channel,
        mut additional: Option<&mut Channel>,
        request: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.send(
            &channel
                .send(request)
                .map_err(description("Build AVDTP L2CAP frame"))?,
        )?;
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let packet = self.receive(deadline)?;
            let frame = Frame::parse(&packet).map_err(description("Parse L2CAP frame"))?;
            if frame.cid == 1 {
                self.signalling(channel, additional.as_deref_mut(), &packet)?;
            } else {
                let reply = match channel.receive(&packet) {
                    Err(bt_l2cap::Error::Address) => continue,
                    other => other.map_err(description("Read AVDTP signalling"))?,
                };
                let matching = matches!(reply, [header, signal, ..]
                    if header & 3 != 0 && header >> 4 == request[0] >> 4 && *signal == request[1]);
                if let Some(answer) = source
                    .answer_stream_command(reply)
                    .map_err(description("Answer peer AVDTP command"))?
                {
                    self.send(
                        &channel
                            .send(&answer)
                            .map_err(description("Build AVDTP answer"))?,
                    )?;
                }
                if matching {
                    return Ok(reply.to_vec());
                }
            }
        }
    }
}

fn log_signalling(direction: &str, mut payload: &[u8]) {
    while let [code, id, low, high, rest @ ..] = payload {
        let len = usize::from(u16::from_le_bytes([*low, *high]));
        let Some((params, tail)) = rest.split_at_checked(len) else {
            break;
        };
        if matches!(*code, 1..=7 | 0x0a | 0x0b) {
            println!("{direction} L2CAP command 0x{code:02x}, id {id}, parameters {params:02x?}.");
        } else {
            println!("{direction} L2CAP command 0x{code:02x}, id {id}, {len} parameter bytes.");
        }
        payload = tail;
    }
}
