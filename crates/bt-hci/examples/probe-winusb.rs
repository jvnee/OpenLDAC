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
    let flag = args.next();
    let mut approved = false;
    let mut fixture = None;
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
                    } else if option == "--clip" && fixture.is_none() {
                        fixture = Some(args.next().ok_or("Provide an LDAC file after --clip.")?);
                    } else {
                        return Err("Use --clip <file> with --avdtp or --pair. Only --pair takes --yes.".into());
                    }
                }
            }
            match operation {
                "--pair" => winusb::HeadsetCheck::Pair(address, approved),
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
    winusb::probe(&path, check, clip.as_ref())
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
