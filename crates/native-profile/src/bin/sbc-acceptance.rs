//! Short synthetic receiver check. Run only while the playback service is stopped.
#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use audio_io::fixed_encoder::FixedEncoder;
    use bt_avdtp::a2dp::{FixedCodec, SbcConfig, SbcOptions};
    use ldac_core::encode::Quality;
    use native_profile::{AudioSession, windows::WindowsLink};
    use std::{
        io, thread,
        time::{Duration, Instant},
    };
    let options = SbcOptions {
        bitpool: 53,
        override_maximum: true,
        ..Default::default()
    };
    let mut session = AudioSession::prepare_sbc(WindowsLink::connect()?, options)?;
    let base: SbcConfig = session
        .sbc_config()
        .ok_or_else(|| io::Error::other("missing SBC configuration"))?;
    println!(
        "Negotiated SBC: mode {}, max {}, MTU payload {}",
        base.encoder_mode(),
        base.advertised_maximum(),
        session.sbc_payload_capacity()
    );
    let mut encoder = FixedEncoder::new(FixedCodec::Sbc(base)).map_err(io::Error::other)?;
    session.start()?;
    for pool in [53, 27] {
        let config = base.with_bitpool(pool);
        println!(
            "Playing synthetic tone at bitpool {} (requested {pool})",
            config.bitpool()
        );
        encoder.set_sbc_config(config);
        let start = Instant::now();
        for block in 0..1500 {
            let mut left = [0.0; 128];
            let mut right = [0.0; 128];
            for i in 0..128 {
                let phase = (block * 128 + i) as f64 * std::f64::consts::TAU * 440.0 / 48_000.0;
                left[i] = phase.sin() * 0.035;
                right[i] = left[i];
            }
            let mut frame = Vec::new();
            encoder
                .append(&left, &right, &mut frame)
                .map_err(io::Error::other)?;
            let deadline = start + Duration::from_secs_f64(block as f64 * 128.0 / 48_000.0);
            thread::sleep(deadline.saturating_duration_since(Instant::now()));
            session.send_at_quality(&frame, Some(Quality::Kbps660))?;
        }
    }
    session.close()?;
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
