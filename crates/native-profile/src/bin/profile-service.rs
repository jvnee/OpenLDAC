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
            OnceLock,
            atomic::{AtomicBool, AtomicPtr, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use super::capture_worker::CaptureWorker;
    use ldac_core::encode::Quality;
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
            "Waiting for the OpenLDAC native test profile.",
        );
        supervise();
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

    fn supervise() {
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
            let result = match WindowsLink::connect_with_shutdown(&STOP) {
                Ok(link) => stream(link),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            };
            let message = result.err().map(|error| error.to_string());
            if message != last_error {
                if let Some(text) = &message {
                    log(EVENTLOG_WARNING_TYPE, text);
                }
                last_error = message;
            }
            // A configured profile remains present while its headset reconnects.
            // Retry promptly so a completed Bluetooth connection is not followed
            // by an additional two-second polling delay.
            for _ in 0..3 {
                if STOP.load(Ordering::Acquire) {
                    return;
                }
                if let Some(subscription) = &changes {
                    match subscription.wait(100) {
                        Ok(true) => break,
                        Ok(false) => continue,
                        Err(error) => {
                            log(EVENTLOG_WARNING_TYPE, &error.to_string());
                            changes = None;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }

    fn stream(link: WindowsLink) -> io::Result<()> {
        let _audio_thread = super::audio_thread::AudioThread::enter()?;
        let (capture, rate) = CaptureWorker::start(RENDER_ENDPOINT.get().cloned(), SAMPLE_RATES)?;
        let hop = f64::from(rate.samples_per_channel());
        let sample_rate = f64::from(rate.hertz());
        let mut session = LdacSession::prepare(link, rate, Quality::Kbps990)?;
        // Complete the potentially slow peer Start transaction before producing
        // encoded audio. Startup must not fill and overflow the live queue.
        session.start()?;
        capture.activate();
        log(
            EVENTLOG_INFORMATION_TYPE,
            &format!(
                "Ready for buffered native LDAC at {} Hz from the configured Windows render endpoint.",
                rate.hertz()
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
        let mut reserve = std::collections::VecDeque::new();
        let mut primed = false;
        while !STOP.load(Ordering::Acquire) {
            if !primed {
                if let Some(packet) = capture.receive()? {
                    reserve.push_back(packet);
                }
                if reserve.len() < 12 {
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
            if session.frames_per_packet(Quality::Kbps990) >= 2 {
                let next = match reserve.pop_front() {
                    Some(next) => Some(next),
                    None => capture.receive()?,
                };
                if let Some(next) = next {
                    packet.bytes.extend_from_slice(&next.bytes);
                    packet.audible |= next.audible;
                    packet.discontinuity |= next.discontinuity;
                    encoded_hops += 1;
                }
            }
            if packet.discontinuity {
                clock_resets += 1;
                origin = Instant::now();
                samples = 0.0;
            }
            let now = Instant::now();
            if now >= next_control {
                next_control = now + Duration::from_millis(250);
                let was_streaming = session.is_streaming();
                session.poll_control()?;
                if was_streaming != session.is_streaming() {
                    peer_paused = was_streaming;
                    if !peer_paused {
                        origin = Instant::now();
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
                    samples = 0.0;
                }
            } else if now.saturating_duration_since(last_sound) >= Duration::from_secs(3) {
                if session.is_streaming() {
                    session.suspend()?;
                }
                peer_paused = false;
            }
            if !session.is_streaming() {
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
            session.send_encoded(&packet.bytes)?;
            peak_send = peak_send.max(send_started.elapsed());
            sent_packets += 1;
            sent_codec_bytes += packet.bytes.len() as u64;
            samples += hop * f64::from(encoded_hops);
            let elapsed = measured_from.elapsed();
            if elapsed >= Duration::from_secs(3) {
                let (drops, resets, frames, gaps, inserted, discarded) = capture.diagnostics();
                let kbps = sent_codec_bytes as f64 * 8.0 / elapsed.as_secs_f64() / 1000.0;
                log(
                    EVENTLOG_INFORMATION_TYPE,
                    &format!(
                        "Native LDAC: {kbps:.1} kbps codec payload over {:.1} s, {sent_packets} packets, {underruns} underruns, {clock_resets} buffer clock resets, {:.1} ms peak lateness, {:.1} ms peak send. Capture totals: {drops} queue drops, {resets} PCM resets, {frames} frames, {gaps} WASAPI discontinuities, {inserted} inserted frames, {discarded} discarded frames. Format: {} Hz stereo.",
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
        session.close()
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
