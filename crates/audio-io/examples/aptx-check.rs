//! Offline encoder fixture. The bundled aptX DLL must be beside this executable.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use audio_io::fixed_encoder::FixedEncoder;
    use bt_avdtp::a2dp::FixedCodec;
    let folder = std::env::args().nth(1).ok_or("provide an output folder")?;
    std::fs::create_dir_all(&folder)?;
    for hd in [false, true] {
        let codec = FixedCodec::Aptx { hd };
        let mut encoder = FixedEncoder::new(codec)?;
        let mut encoded = Vec::new();
        for block in 0..750 {
            let (mut left, mut right) = ([0.0; 128], [0.0; 128]);
            for i in 0..128 {
                let t = (block * 128 + i) as f64 / 48_000.0;
                let depth = if hd { 8_388_608.0 } else { 32768.0 };
                left[i] = ((t * std::f64::consts::TAU * 440.0).sin() * 0.1 * depth).round() / depth;
                right[i] =
                    ((t * std::f64::consts::TAU * 880.0).sin() * 0.1 * depth).round() / depth;
            }
            encoder.append(&left, &right, &mut encoded)?;
        }
        if encoded.len() != 750 * codec.frame_bytes() {
            return Err("incorrect aptX output length".into());
        }
        let name = if hd { "hd.aptxhd" } else { "classic.aptx" };
        std::fs::write(std::path::Path::new(&folder).join(name), &encoded)?;
        println!(
            "{}: {} bytes, 96000 stereo input samples",
            codec.name(),
            encoded.len()
        );
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
