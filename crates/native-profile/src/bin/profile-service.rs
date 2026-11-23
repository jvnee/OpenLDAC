#[cfg(windows)]
mod lab {
    use std::{
        collections::VecDeque,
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

    use audio_io::loopback::Loopback;
    use ldac_core::{Rate, encode::Quality};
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
            let result = match WindowsLink::connect() {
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
            for _ in 0..20 {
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
        // A configured endpoint has its own Windows volume and format. If it is
        // missing, retry the same endpoint without capturing other Windows audio.
        let mut capture = match RENDER_ENDPOINT.get() {
            Some(id) => Loopback::start_from_endpoint(id, SAMPLE_RATES),
            None => Loopback::start_for_rates(SAMPLE_RATES),
        }
        .map_err(io::Error::other)?;
        let rate = Rate::from_hertz(capture.sample_rate())
            .ok_or_else(|| io::Error::other("unsupported LDAC sample rate"))?;
        let hop = usize::from(rate.samples_per_channel());
        let sample_rate = f64::from(rate.hertz());
        let limit = rate.hertz() as usize / 8;
        let mut session = LdacSession::prepare(link, rate, Quality::Kbps990)?;
        log(
            EVENTLOG_INFORMATION_TYPE,
            &format!(
                "Ready for LDAC at {} Hz from the {}.",
                rate.hertz(),
                if RENDER_ENDPOINT.get().is_some() {
                    "configured Windows render endpoint"
                } else {
                    "default Windows output"
                }
            ),
        );
        let mut queue = VecDeque::new();
        let mut origin = Instant::now();
        let mut samples = 0.0;
        let mut frames = [[0.0; 2]; 256];
        let mut last_sound = origin;
        let mut next_control = origin;
        let mut peer_paused = false;
        while !STOP.load(Ordering::Acquire) {
            capture.drain(&mut queue).map_err(io::Error::other)?;
            let excess = queue.len().saturating_sub(limit);
            queue.drain(..excess);
            for frame in &mut frames[..hop] {
                *frame = queue.pop_front().unwrap_or([0.0; 2]);
            }
            let now = Instant::now();
            if now >= next_control {
                next_control = now + Duration::from_millis(50);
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
            let audible = frames[..hop]
                .iter()
                .flatten()
                .any(|value| value.abs() > 0.00001);
            if audible {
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
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            let now = Instant::now();
            let deadline = origin + Duration::from_secs_f64(samples / sample_rate);
            let late = now.saturating_duration_since(deadline);
            if late >= Duration::from_millis(32) {
                origin += late;
            }
            thread::sleep(deadline.saturating_duration_since(now));
            session.send_pcm(&frames[..hop])?;
            samples += hop as f64;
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
