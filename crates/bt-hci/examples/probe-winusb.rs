#[cfg(windows)]
#[path = "support/winusb.rs"]
mod winusb;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        eprintln!("Usage: probe-winusb <Bluetooth WinUSB device interface path> [--inquiry]");
        return std::process::ExitCode::FAILURE;
    };
    let prefix = path.to_string_lossy();
    let inquiry = match args.next() {
        None => false,
        Some(flag) if flag == "--inquiry" => true,
        Some(_) => {
            eprintln!("The optional argument is --inquiry.");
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
    match winusb::probe(&path, inquiry) {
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
