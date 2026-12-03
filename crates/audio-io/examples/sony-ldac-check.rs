#[cfg(windows)]
fn main() -> Result<(), String> {
    use audio_io::sony_ldac_encoder::SonyLdacEncoder;
    for (index, rate) in [44_100, 48_000, 88_200, 96_000].into_iter().enumerate() {
        let hop = if rate > 48_000 { 256 } else { 128 };
        let mut encoder = SonyLdacEncoder::new(rate)?;
        let left: Vec<_> = (0..hop).map(|n| (n as f64 * 0.11).sin() * 0.3).collect();
        let right: Vec<_> = (0..hop).map(|n| (n as f64 * 0.07).cos() * 0.2).collect();
        for frame_bytes in [330, 220, 110, 330] {
            for _ in 0..8 {
                let frame = encoder.encode(&left, &right, frame_bytes)?;
                let header = u16::from_be_bytes([frame[1], frame[2]]);
                if frame.len() != frame_bytes
                    || frame[0] != 0xaa
                    || header >> 13 != index as u16
                    || (header >> 11) & 3 != 2
                    || usize::from((header >> 2) & 511) + 4 != frame_bytes
                {
                    return Err("Invalid Sony LDAC frame header or size.".into());
                }
            }
        }
        println!("Bundled Sony LDAC ABI: {rate} Hz, all tiers and live switching passed");
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
