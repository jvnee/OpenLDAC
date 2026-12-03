#[cfg(windows)]
fn main() -> Result<(), String> {
    use audio_io::fixed_encoder::FixedEncoder;
    use bt_avdtp::{Capability, lhdc::LhdcV5Config};
    for bits in [16, 24] {
        let mut cap = LhdcV5Config::local_capability();
        cap[9] = if bits == 16 { 0x14 } else { 0x12 };
        let config = LhdcV5Config::select(&[
            Capability {
                category: 1,
                bytes: &[],
            },
            Capability {
                category: 7,
                bytes: &cap,
            },
        ])
        .map_err(|e| format!("{e:?}"))?;
        let mut encoder = FixedEncoder::new(bt_avdtp::a2dp::FixedCodec::LhdcV5(config))?;
        let mut reference = FixedEncoder::new(bt_avdtp::a2dp::FixedCodec::LhdcV5(config))?;
        let mut untouched = vec![0x5a];
        if encoder
            .append(&[f64::NAN; 240], &[0.0; 240], &mut untouched)
            .is_ok()
            || untouched != [0x5a]
        {
            return Err("LHDC V5 accepted invalid PCM or changed the output buffer.".into());
        }
        for frame in 0..400 {
            let left: Vec<_> = (0..240)
                .map(|n| {
                    ((frame * 240 + n) as f64 * std::f64::consts::TAU * 440.0 / 48000.0).sin() * 0.3
                })
                .collect();
            let right: Vec<_> = (0..240)
                .map(|n| {
                    ((frame * 240 + n) as f64 * std::f64::consts::TAU * 997.0 / 48000.0).sin() * 0.2
                })
                .collect();
            let mut encoded = Vec::new();
            encoder.append(&left, &right, &mut encoded)?;
            let mut expected = Vec::new();
            reference.append(&left, &right, &mut expected)?;
            if encoded != expected {
                return Err("Rejected PCM advanced the LHDC encoder state.".into());
            }
            if config.frame_count(&encoded).map_err(|e| format!("{e:?}"))? != 1
                || encoded.len() > 252
            {
                return Err("LHDC V5 packet boundary failure.".into());
            }
        }
        println!("Bundled LHDC V5 ABI: 48 kHz {bits}-bit, 400 complete frames within budget");
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
