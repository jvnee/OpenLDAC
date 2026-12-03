//! Offline peak-limited AAC fixtures through the same encoder used by playback.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use audio_io::fdk_aac_encoder::FdkAacEncoder;
    use bt_avdtp::{Capability, aac::AacConfig};
    let folder =
        std::path::PathBuf::from(std::env::args().nth(1).ok_or("provide an output folder")?);
    std::fs::create_dir_all(&folder)?;
    let config = AacConfig::select(&[
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability {
            category: 7,
            bytes: &[0, 2, 0x40, 0, 0x84, 3, 0xe8, 0],
        },
    ])
    .map_err(|e| format!("AAC capabilities: {e:?}"))?;
    for mtu in [220_u16, 440, 672, 895] {
        for complex in [false, true] {
            let mut encoder = FdkAacEncoder::new(256_000, mtu)?;
            let mut adts = Vec::new();
            let mut latm = Vec::new();
            let mut noise = 0x12345678_u32;
            let (mut frames, mut largest) = (0, 0);
            for block in 0..1200 {
                let (mut left, mut right) = ([0.0; 1024], [0.0; 1024]);
                for i in 0..1024 {
                    let time = (block * 1024 + i) as f64 / 48_000.0;
                    left[i] = (time * std::f64::consts::TAU * 440.0).sin() * 0.1;
                    right[i] = (time * std::f64::consts::TAU * 880.0).sin() * 0.1;
                    if complex {
                        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let gain = if (block * 1024 + i) % 24_000 < 1200 {
                            0.18
                        } else {
                            0.02
                        };
                        let random = (f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0) * gain;
                        let envelope = 0.3 + 0.7 * (time * 1.7).sin().abs();
                        left[i] = envelope
                            * (left[i]
                                + random
                                + 0.08 * (time * std::f64::consts::TAU * 6127.0).sin());
                        right[i] = envelope
                            * (right[i] - random
                                + 0.06 * (time * std::f64::consts::TAU * 11953.0).sin());
                    }
                }
                for raw in encoder.encode(&left, &right)? {
                    let element = config.latm(&raw).map_err(|e| format!("LATM: {e:?}"))?;
                    if element.len() + 12 > usize::from(mtu) {
                        return Err("AAC frame requires fragmentation".into());
                    }
                    largest = largest.max(element.len() + 12);
                    let length = raw.len() + 7;
                    adts.extend_from_slice(&[
                        0xff,
                        0xf1,
                        0x4c,
                        0x80 | (length >> 11) as u8,
                        (length >> 3) as u8,
                        ((length & 7) << 5) as u8 | 0x1f,
                        0xfc,
                    ]);
                    adts.extend_from_slice(&raw);
                    latm.extend_from_slice(&[
                        0x56,
                        0xe0 | (element.len() >> 8) as u8,
                        element.len() as u8,
                    ]);
                    latm.extend_from_slice(&element);
                    frames += 1;
                }
            }
            let name = format!("{mtu}-{}", if complex { "complex" } else { "tone" });
            std::fs::write(folder.join(format!("{name}.aac")), adts)?;
            std::fs::write(folder.join(format!("{name}.loas")), latm)?;
            std::fs::write(folder.join(format!("{name}.frames")), frames.to_string())?;
            println!(
                "AAC MTU {mtu}: {} bps, {frames} frames, largest complete RTP packet {largest} bytes",
                encoder.bitrate()
            );
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
