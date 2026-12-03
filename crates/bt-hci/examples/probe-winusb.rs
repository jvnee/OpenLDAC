#[cfg(windows)]
#[path = "support/winusb.rs"]
mod winusb;

#[cfg(windows)]
#[path = "support/radio_status.rs"]
mod radio_status;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    outcome(run())
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use std::io::Read;

    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        return radio_status::print();
    };
    if path == "--status" {
        return if args.next().is_none() {
            radio_status::print()
        } else {
            Err("Use --status without additional arguments.".into())
        };
    }
    if path == "--audio-format" {
        if args.next().is_some() {
            return Err("Use --audio-format without additional arguments.".into());
        }
        println!("{}", audio_io::loopback::default_format()?);
        return Ok(());
    }
    let flag = args.next();
    let mut approved = false;
    let mut replace_existing = false;
    let mut fixture = None;
    let mut quality = None;
    let mut limit = None;
    let mut stop_file = None;
    let mut bitrate_file = None;
    let mut codec = None;
    let mut diagnostics = false;
    let check = match flag.as_deref().and_then(std::ffi::OsStr::to_str) {
        None if flag.is_none() => winusb::HeadsetCheck::None,
        Some("--inquiry") => winusb::HeadsetCheck::Inquiry,
        Some(operation @ ("--name" | "--link" | "--avdtp" | "--pair")) => {
            let address = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(bt_hci::inquiry::Address::from_hex)
                .ok_or("Provide the headset's 12-digit hexadecimal Classic Bluetooth address.")?;
            if matches!(operation, "--avdtp" | "--pair") {
                while let Some(option) = args.next() {
                    if option == "--yes" && operation == "--pair" && !approved {
                        approved = true;
                    } else if option == "--replace-bond" && operation == "--pair" && !replace_existing {
                        replace_existing = true;
                    } else if option == "--diag" && !diagnostics {
                        diagnostics = true;
                    } else if option == "--clip" && fixture.is_none() && quality.is_none() {
                        fixture = Some(args.next().ok_or("Provide an LDAC file after --clip.")?);
                    } else if option == "--loopback" && fixture.is_none() && quality.is_none() {
                        quality = Some(args.next().as_deref().and_then(std::ffi::OsStr::to_str)
                            .and_then(|value| value.parse().ok()).and_then(ldac_core::encode::Quality::from_kbps)
                            .ok_or("Use --loopback with 330, 660, or 990 kbps.")?);
                    } else if option == "--seconds" && limit.is_none() {
                        let seconds = args.next().as_deref().and_then(std::ffi::OsStr::to_str)
                            .and_then(|value| value.parse::<u32>().ok())
                            .filter(|&value| value > 0)
                            .ok_or("Pass a positive number of seconds after --seconds.")?;
                        limit = Some(std::time::Duration::from_secs(u64::from(seconds)));
                    } else if option == "--stop-file" && stop_file.is_none() {
                        stop_file = Some(std::path::PathBuf::from(args.next().ok_or("Provide a path after --stop-file.")?));
                    } else if option == "--bitrate-file" && bitrate_file.is_none() {
                        bitrate_file = Some(std::path::PathBuf::from(args.next().ok_or("Provide a path after --bitrate-file.")?));
                    } else if option == "--codec" && codec.is_none() {
                        codec = Some(match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                            Some("auto") => winusb::CodecChoice::Auto,
                            Some("ldac") => winusb::CodecChoice::Ldac,
                            Some("sbc") => winusb::CodecChoice::Sbc,
                            Some("sbc-xq") => winusb::CodecChoice::SbcXq,
                            Some("aptx") => winusb::CodecChoice::Aptx,
                            Some("aptx-hd") => winusb::CodecChoice::AptxHd,
                            Some("opus") => winusb::CodecChoice::Opus,
                            Some("opus-pipewire") => winusb::CodecChoice::OpusPipeWire,
                            Some("lhdc-v5") => winusb::CodecChoice::LhdcV5,
                            _ => return Err("Use --codec auto, ldac, sbc, sbc-xq, aptx, aptx-hd, opus, opus-pipewire, or lhdc-v5.".into()),
                        });
                    } else {
                        return Err("Pass one playback option with --avdtp or --pair: --clip <file> or --loopback <330|660|990>. Only --pair takes --yes or --replace-bond.".into());
                    }
                }
            }
            match operation {
                "--pair" => winusb::HeadsetCheck::Pair { address, approved, replace_existing },
                "--avdtp" => winusb::HeadsetCheck::Avdtp(address),
                "--link" => winusb::HeadsetCheck::Link(address),
                _ => winusb::HeadsetCheck::Name(bt_hci::inquiry::RemoteNameRequest::new(address)),
            }
        }
        _ => return Err("Use --status, --inquiry, or --name, --link, --avdtp, or --pair with a 12-digit address.".into()),
    };
    if args.next().is_some()
        || !path
            .to_string_lossy()
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"\\?\USB#"))
    {
        return Err("Provide one USB device interface path from PnPUtil.".into());
    }
    if (limit.is_some()
        || stop_file.is_some()
        || bitrate_file.is_some()
        || codec.is_some()
        || diagnostics)
        && quality.is_none()
    {
        return Err("Playback control options require --loopback.".into());
    }
    let mut bytes = Vec::new();
    let clip = if let Some(path) = fixture {
        const BYTE_LIMIT: u64 = 1_500_000;
        std::fs::File::open(path)
            .and_then(|file| file.take(BYTE_LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|error| format!("Read reference LDAC clip: {error}"))?;
        if bytes.len() as u64 > BYTE_LIMIT {
            return Err("Use an LDAC clip of at most 1.5 MB.".into());
        }
        let clip = bt_avdtp::a2dp::LdacClip::new(&bytes)
            .map_err(|error| format!("Invalid reference LDAC clip: {error:?}"))?;
        if clip.duration() > std::time::Duration::from_secs(10) {
            return Err("Use an LDAC clip of at most 10 seconds.".into());
        }
        println!(
            "Loaded {:.3} seconds of raw LDAC stereo at {} Hz.",
            clip.duration().as_secs_f64(),
            clip.rate().hertz()
        );
        Some(clip)
    } else {
        None
    };
    let playback = clip.as_ref().map(winusb::Playback::Clip).or_else(|| {
        quality.map(|quality| winusb::Playback::Loopback {
            quality,
            limit,
            stop_file: stop_file.as_deref(),
            bitrate_file: bitrate_file.as_deref(),
            codec: codec.unwrap_or(winusb::CodecChoice::Ldac),
            diagnostics,
        })
    });
    winusb::probe(&path, check, playback)
}

#[cfg(windows)]
fn outcome(result: Result<(), String>) -> std::process::ExitCode {
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("This probe requires Windows and a dedicated WinUSB Bluetooth controller.");
    std::process::ExitCode::FAILURE
}
