#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::{
        f64::consts::TAU,
        io, thread,
        time::{Duration, Instant},
    };

    use ldac_core::{Rate, encode::Quality};
    use native_profile::{LdacSession, windows::WindowsLink};

    let mut arguments = std::env::args().skip(1);
    let seconds = arguments
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| (1..=10).contains(value));
    let quality = arguments
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .and_then(Quality::from_kbps);
    let rate = match arguments.next() {
        Some(value) => value.parse::<u32>().ok().and_then(Rate::from_hertz),
        None => Some(Rate::Hz48000),
    };
    let (Some(seconds), Some(quality), Some(rate), None) =
        (seconds, quality, rate, arguments.next())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: profile-tone <1–10 seconds> <330|660|990> [44100|48000|88200|96000]",
        ));
    };

    let mut session = LdacSession::connect(WindowsLink::connect()?, rate, quality)?;
    let hop = usize::from(rate.samples_per_channel());
    let sample_rate = f64::from(rate.hertz());
    let mut origin = Instant::now();
    let mut sent = 0;
    for offset in (0..seconds * rate.hertz()).step_by(hop) {
        let frames: [[f64; 2]; 256] = std::array::from_fn(|index| {
            let angle = TAU * 440.0 * f64::from(offset + index as u32) / sample_rate;
            [0.012 * angle.sin(); 2]
        });
        let now = Instant::now();
        let deadline = origin + Duration::from_secs_f64(f64::from(offset) / sample_rate);
        if now.saturating_duration_since(deadline) > Duration::from_millis(32) {
            origin += now.duration_since(deadline);
        }
        thread::sleep(deadline.saturating_duration_since(now));
        session.send_pcm(&frames[..hop])?;
        sent += 1;
    }
    session.close()?;
    println!("Submitted {sent} LDAC media packets via the Windows profile.");
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native Bluetooth profile probe requires Windows.");
    std::process::exit(1);
}
