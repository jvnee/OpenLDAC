#[cfg(windows)]
#[path = "support/audio_thread.rs"]
mod audio_thread;

#[cfg(windows)]
#[path = "support/capture_worker.rs"]
mod capture_worker;

#[cfg(windows)]
mod lab {
    use std::{
        ffi::c_void,
        io,
        ptr::{null, null_mut},
        sync::{
            Arc, OnceLock,
            atomic::{AtomicBool, AtomicPtr, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use super::capture_worker::CaptureWorker;
    use ldac_core::encode::Quality;
    use native_profile::playback::{
        Adaptive, Control, DeliveryWindow, Mode, Phase, Pressure, Reason, Retry,
    };
    use native_profile::{
        LdacSession,
        windows::{ProfileChanges, WindowsLink},
    };
    use windows_sys::{
        Win32::System::EventLog::{
            DeregisterEventSource, EVENTLOG_INFORMATION_TYPE, EVENTLOG_WARNING_TYPE,
            RegisterEventSourceW, ReportEventW,
        },
        Win32::System::Services::{
            RegisterServiceCtrlHandlerW, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP,
            SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS,
            SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS,
            SetServiceStatus, StartServiceCtrlDispatcherW,
        },
        core::PWSTR,
        w,
    };

    const SERVICE: *const u16 = w!("OpenLDACNativeLab");
    pub const SAMPLE_RATES: &[u32] = &[44_100, 48_000, 88_200, 96_000];
    static STOP: AtomicBool = AtomicBool::new(false);
    static SERVICE_HANDLE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static RENDER_ENDPOINT: OnceLock<String> = OnceLock::new();

    pub fn dispatch(endpoint: Option<String>) -> io::Result<()> {
        if let Some(id) = endpoint {
            RENDER_ENDPOINT
                .set(id)
                .map_err(|_| io::Error::other("the render endpoint was already configured"))?;
        }
        let table = [
            SERVICE_TABLE_ENTRYW {
                lpServiceName: SERVICE.cast_mut(),
                lpServiceProc: Some(start),
            },
            SERVICE_TABLE_ENTRYW {
                lpServiceName: null_mut(),
                lpServiceProc: None,
            },
        ];
        // SCM calls the service entry point while this synchronous call holds the table live.
        if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    unsafe extern "system" fn start(_: u32, _: *mut PWSTR) {
        // The service name and callback have static lifetime.
        let handle = unsafe { RegisterServiceCtrlHandlerW(SERVICE, Some(control)) };
        if handle.is_null() {
            return;
        }
        SERVICE_HANDLE.store(handle, Ordering::Release);
        report(SERVICE_RUNNING);
        log(
            EVENTLOG_INFORMATION_TYPE,
            "Waiting for the serein native test profile.",
        );
        let control = Arc::new(Control::default());
        let server = native_profile::windows::control::start(control.clone(), &STOP)
            .map_err(|error| {
                log(
                    EVENTLOG_WARNING_TYPE,
                    &format!("Playback controls unavailable: {error}"),
                )
            })
            .ok();
        supervise(&control);
        if let Some(server) = server {
            let _ = server.join();
        }
        report(SERVICE_STOPPED);
    }

    unsafe extern "system" fn control(command: u32) {
        if matches!(command, SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN) {
            report(SERVICE_STOP_PENDING);
            STOP.store(true, Ordering::Release);
        }
    }

    fn report(state: u32) {
        let handle = SERVICE_HANDLE.load(Ordering::Acquire);
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: if state == SERVICE_RUNNING {
                SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
            } else {
                0
            },
            dwWin32ExitCode: 0,
            dwServiceSpecificExitCode: 0,
            dwCheckPoint: u32::from(state == SERVICE_STOP_PENDING),
            dwWaitHint: if state == SERVICE_STOP_PENDING {
                30_000
            } else {
                0
            },
        };
        // The handle belongs to this service invocation and the status only lives for this call.
        unsafe { SetServiceStatus(handle, &status) };
    }

    fn supervise(control: &Arc<Control>) {
        let mut retry = Retry::default();
        // Subscribe before enumerating so a profile arriving during lookup wakes the next attempt.
        let mut changes = match ProfileChanges::subscribe() {
            Ok(changes) => Some(changes),
            Err(error) => {
                log(EVENTLOG_WARNING_TYPE, &error.to_string());
                None
            }
        };
        let mut last_error = None;
        while !STOP.load(Ordering::Acquire) {
            let generation = control.generation();
            let attempt = Instant::now();
            let result = match WindowsLink::connect_with_shutdown(&STOP) {
                Ok(link) => {
                    let key = link.device_key();
                    control.bind(key, || native_profile::windows::control::load_settings(key));
                    if control.settings().enabled {
                        control.phase(Phase::Connecting);
                        stream(link, control)
                    } else {
                        control.phase(Phase::Paused);
                        Ok(())
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    control.phase(Phase::Waiting);
                    Ok(())
                }
                Err(error) => Err(error),
            };
            let message = result.err().map(|error| error.to_string());
            let delay = if message.is_some() {
                control.phase(Phase::Recovering);
                retry.failed()
            } else {
                retry.reset();
                250
            };
            if attempt.elapsed() >= Duration::from_secs(5) {
                retry.reset();
            }
            if message != last_error {
                if let Some(text) = &message {
                    log(EVENTLOG_WARNING_TYPE, text);
                }
                last_error = message;
            }
            // A configured profile remains present while its headset reconnects.
            // Retry promptly so a completed Bluetooth connection is not followed
            // by an additional two-second polling delay.
            for _ in 0..delay.div_ceil(50) {
                if STOP.load(Ordering::Acquire) {
                    return;
                }
                if generation != control.generation() {
                    break;
                }
                if let Some(subscription) = &changes {
                    match subscription.wait(50) {
                        Ok(true) => break,
                        Ok(false) => continue,
                        Err(error) => {
                            log(EVENTLOG_WARNING_TYPE, &error.to_string());
                            changes = None;
                        }
                    }
                } else {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    fn stream(link: WindowsLink, control: &Arc<Control>) -> io::Result<()> {
        let generation = control.generation();
        let settings = control.settings();
        let _audio_thread = super::audio_thread::AudioThread::enter()?;
        let (mut capture, rate) = CaptureWorker::start(
            RENDER_ENDPOINT.get().cloned(),
            SAMPLE_RATES,
            control.clone(),
            settings.latency,
        )?;
        let hop = if settings.codec == 3 {
            1024.0
        } else if settings.codec == 7 {
            240.0
        } else {
            f64::from(rate.samples_per_channel())
        };
        let sample_rate = f64::from(rate.hertz());
        let fixed_codec = !settings.is_ldac();
        let codec_name = [
            "LDAC", "SBC", "SBC XQ", "AAC", "aptX", "aptX HD", "LDAC", "LHDC V5",
        ][usize::from(settings.codec)];
        let encoder_details = if settings.codec == 6 {
            " Encoder: Sony AOSP."
        } else if settings.codec == 0 {
            " Encoder: serein experimental."
        } else {
            ""
        };
        let mut session = if settings.codec == 7 {
            LdacSession::prepare_lhdcv5(link)?
        } else if settings.codec == 3 {
            LdacSession::prepare_aac_with_ceiling(link, capture.maximum_aac_bitrate())?
        } else if settings.codec == 4 || settings.codec == 5 {
            LdacSession::prepare_aptx(link, settings.codec == 5)?
        } else if settings.codec == 2 {
            LdacSession::prepare_sbc_xq(
                link,
                bt_avdtp::a2dp::SbcOptions {
                    bitpool: settings.sbc_bitpool().unwrap_or(27),
                    override_maximum: settings.sbc_override,
                    ..Default::default()
                },
            )?
        } else if settings.codec == 1 {
            LdacSession::prepare_sbc(
                link,
                bt_avdtp::a2dp::SbcOptions {
                    bitpool: settings.sbc_bitpool().unwrap_or(27),
                    override_maximum: settings.sbc_override,
                    ..Default::default()
                },
            )?
        } else {
            LdacSession::prepare(link, rate, Quality::Kbps330)?
        };
        let ceiling = session.maximum_quality();
        if let Some(config) = session.sbc_config() {
            log(
                EVENTLOG_INFORMATION_TYPE,
                &format!(
                    "Native SBC configuration: {} Hz, mode {}, blocks {}, subbands {}, bitpool range {}..{}, advertised maximum {}, payload capacity {} bytes.",
                    rate.hertz(),
                    config.encoder_mode(),
                    config.blocks(),
                    config.subbands(),
                    config.minimum_bitpool(),
                    config.maximum_bitpool(),
                    config.advertised_maximum(),
                    session.sbc_payload_capacity()
                ),
            );
        }
        let mut current_mode = settings.mode;
        let mut adaptive = Adaptive::resume(current_mode, ceiling, control.quality());
        if fixed_codec {
            control.effective(sbc_quality(current_mode), Reason::Selected);
        } else {
            control.effective(adaptive.quality(), adaptive.reason(adaptive.quality()));
        }
        // Complete the potentially slow peer Start transaction before producing
        // encoded audio. Startup must not fill and overflow the live queue.
        session.start()?;
        if let Some(config) = session.sbc_config() {
            capture.activate_sbc(config, session.sbc_payload_capacity());
        } else if let Some(config) = session.lhdc_config() {
            capture.activate_lhdc(config);
        } else if let Some(config) = session.aac_config() {
            session.require_complete_aac_frames();
            capture.activate_aac(config.bitrate(), session.media_mtu());
        } else {
            capture.activate();
        }
        // The producer enforces the user's current bitpool limit. The sender
        // also accepts previously queued frames after a live override is disabled.
        session.set_sbc_override(true)?;
        log(
            EVENTLOG_INFORMATION_TYPE,
            &format!(
                "Ready for buffered native {codec_name} at {} Hz from the configured Windows render endpoint. Media MTU: {} bytes.",
                rate.hertz(),
                session.media_mtu()
            ),
        );
        let mut origin = Instant::now();
        let mut samples = 0.0;
        let mut last_sound = origin;
        let mut next_control = origin;
        let mut peer_paused = false;
        let mut measured_from = Instant::now();
        let mut sent_packets = 0_u64;
        let mut sent_codec_bytes = 0_u64;
        let mut underruns = 0_u64;
        let mut clock_resets = 0_u64;
        let mut peak_lateness = Duration::ZERO;
        let mut peak_send = Duration::ZERO;
        let reserve_frames = (u64::from(rate.hertz()) * u64::from(settings.latency.sender_ms()))
            .div_ceil(hop as u64 * 1000) as usize;
        let mut reserve = std::collections::VecDeque::with_capacity(reserve_frames + 2);
        let mut observed_from = Instant::now();
        let mut settled_from = observed_from;
        let mut delivery = DeliveryWindow::default();
        let (mut delivery_reset, mut previous_drops) = (false, 0_u64);
        let mut primed = false;
        while !STOP.load(Ordering::Acquire) {
            if session.sbc_needs_range_change(control.settings()) {
                break;
            }
            if !control.settings().enabled || generation != control.generation() {
                break;
            }
            let mode = control.settings().mode;
            if mode != current_mode {
                current_mode = mode;
                adaptive.set_mode(mode);
                if fixed_codec {
                    control.effective(sbc_quality(mode), Reason::Selected);
                } else {
                    control.effective(adaptive.quality(), adaptive.reason(adaptive.quality()));
                }
            }
            if !primed {
                if let Some(packet) = capture.receive()? {
                    reserve.push_back(packet);
                }
                if reserve.len() < reserve_frames {
                    continue;
                }
                primed = true;
                origin = Instant::now();
                samples = 0.0;
            }
            let mut packet = match reserve.pop_front() {
                Some(packet) => packet,
                None => match capture.receive()? {
                    Some(packet) => packet,
                    None => {
                        if session.is_streaming() && last_sound.elapsed() >= Duration::from_secs(3)
                        {
                            session.suspend()?;
                            control.phase(Phase::Waiting);
                            peer_paused = false;
                            measured_from = Instant::now();
                            sent_packets = 0;
                            sent_codec_bytes = 0;
                        }
                        underruns += 1;
                        primed = false;
                        continue;
                    }
                },
            };
            let mut encoded_hops = 1;
            if session.frames_per_packet(packet.quality) >= 2 {
                let next = match reserve.pop_front() {
                    Some(next) => Some(next),
                    None => capture.receive()?,
                };
                if let Some(next) = next {
                    if next.quality != packet.quality
                        || !session.can_batch(packet.bytes.len() + next.bytes.len())
                        || (settings.codec == 1 || settings.codec == 2)
                            && next.bytes.get(2) != packet.bytes.get(2)
                    {
                        reserve.push_front(next);
                    } else {
                        packet.bytes.extend_from_slice(&next.bytes);
                        packet.audible |= next.audible;
                        packet.discontinuity |= next.discontinuity;
                        encoded_hops += 1;
                    }
                }
            }
            if packet.discontinuity {
                clock_resets += 1;
                delivery_reset = true;
                origin = Instant::now();
                samples = 0.0;
            }
            let now = Instant::now();
            if now >= next_control {
                next_control = now + Duration::from_millis(250);
                let was_streaming = session.is_streaming();
                session.poll_control()?;
                if was_streaming != session.is_streaming() {
                    control.phase(if session.is_streaming() {
                        Phase::Connecting
                    } else {
                        Phase::Waiting
                    });
                    peer_paused = was_streaming;
                    if !peer_paused {
                        origin = Instant::now();
                        settled_from = origin;
                        last_sound = origin;
                        samples = 0.0;
                    }
                }
            }
            if packet.audible {
                last_sound = now;
                if !session.is_streaming() && !peer_paused {
                    session.start()?;
                    origin = Instant::now();
                    settled_from = origin;
                    samples = 0.0;
                }
            } else if now.saturating_duration_since(last_sound) >= Duration::from_secs(3) {
                if session.is_streaming() {
                    session.suspend()?;
                    control.phase(Phase::Waiting);
                }
                peer_paused = false;
            }
            if !session.is_streaming() {
                delivery = DeliveryWindow::default();
                delivery_reset = false;
                previous_drops = capture.diagnostics().0;
                observed_from = Instant::now();
                adaptive.observe_delivery(false, Pressure::Clear);
                measured_from = Instant::now();
                sent_packets = 0;
                sent_codec_bytes = 0;
                continue;
            }
            if sent_packets == 0 {
                measured_from = Instant::now();
            }
            let now = Instant::now();
            let deadline = origin + Duration::from_secs_f64(samples / sample_rate);
            let late = now.saturating_duration_since(deadline);
            peak_lateness = peak_lateness.max(late);
            if late >= Duration::from_millis(32) {
                origin += late;
            }
            thread::sleep(deadline.saturating_duration_since(now));
            let send_started = Instant::now();
            let previous_packets = session.sent_media_packets();
            if let Err(error) = session.send_at_quality(&packet.bytes, Some(packet.quality)) {
                capture.stop();
                let before = adaptive.quality();
                let quality = adaptive.send_failed(&error);
                if !fixed_codec {
                    control.effective(quality, adaptive.reason(before));
                }
                return Err(error);
            }
            let send_time = send_started.elapsed();
            peak_send = peak_send.max(send_time);
            delivery.record(late, send_time);
            control.sent(packet.quality);
            control.phase(Phase::Streaming);
            if observed_from.elapsed() >= Duration::from_secs(1) {
                let drops = capture.diagnostics().0;
                let active = last_sound.elapsed() < Duration::from_secs(1)
                    && settled_from.elapsed() >= Duration::from_secs(2);
                let pressure = delivery.pressure(drops != previous_drops, delivery_reset);
                let before = adaptive.quality();
                let quality = adaptive.observe_delivery(active, pressure);
                let reason = adaptive.reason(before);
                if !fixed_codec {
                    control.effective(quality, reason);
                }
                observed_from = Instant::now();
                delivery = DeliveryWindow::default();
                delivery_reset = false;
                previous_drops = drops;
            }
            sent_packets += session
                .sent_media_packets()
                .saturating_sub(previous_packets);
            sent_codec_bytes += packet.bytes.len() as u64;
            samples += hop * f64::from(encoded_hops);
            let elapsed = measured_from.elapsed();
            if elapsed >= Duration::from_secs(3) {
                let (drops, resets, frames, gaps, inserted, discarded) = capture.diagnostics();
                let kbps = sent_codec_bytes as f64 * 8.0 / elapsed.as_secs_f64() / 1000.0;
                let (mix_rate, mix_bits, mix_channels) = capture.source_format();
                let processing_bits = if settings.codec == 3 || settings.codec == 4 {
                    16
                } else if settings.codec == 5 {
                    24
                } else if let Some(config) = session.lhdc_config() {
                    config.bits()
                } else {
                    control.settings().pcm_depth().unwrap_or(32)
                };
                let sbc_details = if let Some(config) = session.sbc_config() {
                    format!(
                        " SBC bitpool: {}. Advertised maximum: {}.",
                        packet.bytes.get(2).copied().unwrap_or(0),
                        config.advertised_maximum()
                    )
                } else {
                    String::new()
                };
                log(
                    EVENTLOG_INFORMATION_TYPE,
                    &format!(
                        "Native {codec_name}: {kbps:.1} kbps codec payload over {:.1} s, {sent_packets} packets, {underruns} underruns, {clock_resets} buffer clock resets, {:.1} ms peak lateness, {:.1} ms peak send. Capture totals: {drops} queue drops, {resets} PCM resets, {frames} frames, {gaps} WASAPI discontinuities, {inserted} inserted frames, {discarded} discarded frames. Format: {} Hz stereo. Windows mix: {mix_rate} Hz {mix_bits}-bit {mix_channels} channels. Processing: {processing_bits}-bit.{sbc_details}{encoder_details}",
                        elapsed.as_secs_f64(),
                        peak_lateness.as_secs_f64() * 1000.0,
                        peak_send.as_secs_f64() * 1000.0,
                        rate.hertz()
                    ),
                );
                measured_from = Instant::now();
                sent_packets = 0;
                sent_codec_bytes = 0;
                underruns = 0;
                clock_resets = 0;
                peak_lateness = Duration::ZERO;
                peak_send = Duration::ZERO;
            }
        }
        capture.stop();
        control.phase(if control.settings().enabled {
            Phase::Connecting
        } else {
            Phase::Paused
        });
        session.close()
    }
    fn sbc_quality(mode: Mode) -> Quality {
        match mode {
            Mode::High => Quality::Kbps990,
            Mode::Stable => Quality::Kbps330,
            _ => Quality::Kbps660,
        }
    }
    fn log(kind: u16, text: &str) {
        let text: Vec<u16> = text.encode_utf16().take(1024).chain([0]).collect();
        let strings = [text.as_ptr()];
        // The event log owns the source handle until deregistration, and copies the text.
        unsafe {
            let source = RegisterEventSourceW(null(), SERVICE);
            if !source.is_null() {
                ReportEventW(
                    source,
                    kind,
                    0,
                    1,
                    null_mut(),
                    1,
                    0,
                    strings.as_ptr(),
                    null(),
                );
                DeregisterEventSource(source);
            }
        }
    }
}

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::io;

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "--service-lab" => lab::dispatch(None),
        [mode, id] if mode == "--service-lab-endpoint" && !id.is_empty() => {
            lab::dispatch(Some(id.clone()))
        }
        [mode, id] if mode == "--check-endpoint" => {
            let capture = audio_io::loopback::Loopback::start_from_endpoint(id, lab::SAMPLE_RATES)
                .map_err(io::Error::other)?;
            println!(
                "The configured Windows endpoint opened at {} Hz.",
                capture.sample_rate()
            );
            Ok(())
        }
        [mode, id, rate] if mode == "--check-capture-format" => {
            let rate = rate
                .parse()
                .map_err(|_| io::Error::other("invalid capture rate"))?;
            let mut capture = audio_io::loopback::Loopback::start_converted(Some(id), rate)
                .map_err(io::Error::other)?;
            let mut samples = std::collections::VecDeque::new();
            for _ in 0..25 {
                capture.drain(&mut samples).map_err(io::Error::other)?;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            println!(
                "Converted capture opened at {} Hz; {} frames drained.",
                capture.sample_rate(),
                samples.len()
            );
            Ok(())
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: profile-service --service-lab-endpoint <id> | --check-endpoint <id> | --service-lab",
        )),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native Bluetooth profile service requires Windows.");
    std::process::exit(1);
}
