//! Bounded synthetic AAC receiver check, with no loopback capture.
#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use audio_io::aac_encoder::AacEncoder;
    use native_profile::{AudioSession, windows::WindowsLink};
    use std::{
        io, thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    // Keep COM ownership on the encoder's thread.
    let status = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
    if status < 0 {
        return Err(io::Error::other(format!("Initialize COM: {status:#x}")));
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _com = Com;
    for ticks in [1024_u32] {
        let mut session = AudioSession::prepare_aac(WindowsLink::connect()?)?;
        let bitrate = session
            .aac_config()
            .ok_or_else(|| io::Error::other("missing AAC configuration"))?
            .bitrate();
        let mut encoder = AacEncoder::new(bitrate).map_err(io::Error::other)?;
        session.start()?;
        println!("AAC tone: {bitrate} bps, {ticks} RTP ticks per 1024 samples");
        let start = Instant::now();
        let mut packets = 0_u32;
        for block in 0..190 {
            let mut left = [0.0; 1024];
            let mut right = [0.0; 1024];
            for i in 0..1024 {
                let phase = (block * 1024 + i) as f64 * std::f64::consts::TAU * 440.0 / 48_000.0;
                left[i] = phase.sin() * 0.035;
                right[i] = left[i];
            }
            for frame in encoder.encode(&left, &right).map_err(io::Error::other)? {
                let deadline = start + Duration::from_secs_f64(packets as f64 * 1024.0 / 48_000.0);
                thread::sleep(deadline.saturating_duration_since(Instant::now()));
                session.set_transport_timestamp(packets.wrapping_mul(ticks));
                session.send_encoded(&frame)?;
                packets += 1;
            }
        }
        session.close()?;
        println!("Sent {packets} AAC tone frames");
        thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
