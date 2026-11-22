#[cfg(windows)]
#[path = "support/winusb.rs"]
mod winusb;

#[cfg(windows)]
#[path = "support/radio_status.rs"]
mod radio_status;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        return outcome(radio_status::print());
    };
    if path == "--status" && args.next().is_none() {
        return outcome(radio_status::print());
    }
    let prefix = path.to_string_lossy();
    let check = match args.next() {
        None => winusb::HeadsetCheck::None,
        Some(flag) if flag == "--inquiry" => winusb::HeadsetCheck::Inquiry,
        Some(flag)
            if flag == "--name" || flag == "--link" || flag == "--avdtp" || flag == "--pair" =>
        {
            let Some(address) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(bt_hci::inquiry::Address::from_hex)
            else {
                eprintln!("Provide the headset's 12-digit hexadecimal Classic Bluetooth address.");
                return std::process::ExitCode::FAILURE;
            };
            if flag == "--pair" {
                let approved = match args.next() {
                    None => false,
                    Some(option) if option == "--yes" => true,
                    Some(_) => {
                        eprintln!("The optional --pair confirmation flag is --yes.");
                        return std::process::ExitCode::FAILURE;
                    }
                };
                winusb::HeadsetCheck::Pair(address, approved)
            } else if flag == "--avdtp" {
                winusb::HeadsetCheck::Avdtp(address)
            } else if flag == "--link" {
                winusb::HeadsetCheck::Link(address)
            } else {
                winusb::HeadsetCheck::Name(bt_hci::inquiry::RemoteNameRequest::new(address))
            }
        }
        Some(_) => {
            eprintln!(
                "Use --status, --inquiry, or --name, --link, --avdtp, or --pair with a 12-digit address."
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    if args.next().is_some()
        || !prefix
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"\\?\USB#"))
    {
        eprintln!("Provide one USB device interface path from PnPUtil.");
        return std::process::ExitCode::FAILURE;
    }
    outcome(winusb::probe(&path, check))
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
