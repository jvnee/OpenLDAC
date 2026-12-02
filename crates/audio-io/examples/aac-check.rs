#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    let _com = Com;
    let path = std::env::args()
        .nth(1)
        .ok_or("provide an output directory")?;
    std::fs::create_dir_all(&path)?;
    let blocks: usize = std::env::args()
        .nth(2)
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(100);
    if !(100..=3000).contains(&blocks) {
        return Err("use 100 to 3000 input blocks".into());
    }
    let complex = match std::env::args().nth(3).as_deref() {
        None => false,
        Some("complex") => true,
        _ => return Err("the optional signal argument is complex".into()),
    };
    for bitrate in [96_000, 128_000, 160_000, 192_000, 256_000, 320_000] {
        let mut encoder = match audio_io::aac_encoder::AacEncoder::new(bitrate) {
            Ok(encoder) => encoder,
            Err(error) => {
                println!("AAC {bitrate}: unavailable ({error})");
                continue;
            }
        };
        let mut stream = Vec::new();
        let mut latm_stream = Vec::new();
        let mut transports: Vec<_> = [440_u16, 672, 895]
            .into_iter()
            .map(|mtu| {
                (
                    mtu,
                    bt_avdtp::a2dp::RtpStream::new(65_530, u32::MAX - 2047, 1),
                    Vec::new(),
                    0_usize,
                )
            })
            .collect();
        let caps = [
            0,
            2,
            0x40,
            0,
            0x84,
            (bitrate >> 16) as u8,
            (bitrate >> 8) as u8,
            bitrate as u8,
        ];
        let config = bt_avdtp::aac::AacConfig::select(&[
            bt_avdtp::Capability {
                category: 1,
                bytes: &[],
            },
            bt_avdtp::Capability {
                category: 7,
                bytes: &caps,
            },
        ])
        .map_err(|e| format!("AAC test configuration: {e:?}"))?;
        let mut frames = 0;
        let mut noise = 0x12345678_u32;
        for block in 0..blocks {
            let mut left = [0.0; 1024];
            let mut right = [0.0; 1024];
            for i in 0..1024 {
                let time = (block * 1024 + i) as f64 / 48_000.0;
                left[i] = (time * std::f64::consts::TAU * 440.0).sin() * 0.1;
                right[i] = (time * std::f64::consts::TAU * 880.0).sin() * 0.1;
                if complex {
                    noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let transient = if (block * 1024 + i) % 24_000 < 1200 {
                        0.18
                    } else {
                        0.02
                    };
                    let random = (f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0) * transient;
                    let envelope = 0.3 + 0.7 * (time * 1.7).sin().abs();
                    left[i] = envelope
                        * (left[i] + random + 0.08 * (time * std::f64::consts::TAU * 6127.0).sin());
                    right[i] = envelope
                        * (right[i] - random
                            + 0.06 * (time * std::f64::consts::TAU * 11953.0).sin());
                }
            }
            for raw in encoder.encode(&left, &right)? {
                let length = raw.len() + 7;
                // ADTS is used only by this independent decoder fixture, never on Bluetooth.
                stream.extend_from_slice(&[
                    0xff,
                    0xf1,
                    0x4c,
                    0x80 | (length >> 11) as u8,
                    (length >> 3) as u8,
                    ((length & 7) << 5) as u8 | 0x1f,
                    0xfc,
                ]);
                stream.extend_from_slice(&raw);
                let element = (if frames % 128 == 0 {
                    config.latm(&raw)
                } else {
                    config.latm_reusing_config(&raw)
                })
                .map_err(|e| format!("LATM fixture: {e:?}"))?;
                latm_stream.extend_from_slice(&[
                    0x56,
                    0xe0 | (element.len() >> 8) as u8,
                    element.len() as u8,
                ]);
                latm_stream.extend_from_slice(&element);
                // Exercise the real packetizer, then reconstruct at the receiver seam.
                // Independent decoders inspect the reconstructed LATM files below.
                for (mtu, rtp, stream, fragmented) in &mut transports {
                    let packets = rtp
                        .aac_packets(&element, *mtu)
                        .map_err(|e| format!("AAC packetization: {e:?}"))?;
                    *fragmented += usize::from(packets.len() > 1);
                    let mut reconstructed = Vec::new();
                    let timestamp = &packets[0][4..8];
                    for (index, packet) in packets.iter().enumerate() {
                        if packet.len() > usize::from(*mtu)
                            || &packet[4..8] != timestamp
                            || (packet[1] & 0x80 != 0) != (index + 1 == packets.len())
                        {
                            return Err("AAC transport boundary violation".into());
                        }
                        reconstructed.extend_from_slice(&packet[12..]);
                    }
                    if reconstructed != element {
                        return Err("AAC payload changed during fragmentation".into());
                    }
                    stream.extend_from_slice(&[
                        0x56,
                        0xe0 | (reconstructed.len() >> 8) as u8,
                        reconstructed.len() as u8,
                    ]);
                    stream.extend_from_slice(&reconstructed);
                }
                frames += 1;
            }
        }
        if frames < blocks.saturating_sub(10) {
            return Err("AAC encoder stopped producing frames".into());
        }
        println!("AAC {bitrate}: {frames} frames, {} bytes", stream.len());
        std::fs::write(
            std::path::Path::new(&path).join(format!("{bitrate}.aac")),
            stream,
        )?;
        std::fs::write(
            std::path::Path::new(&path).join(format!("{bitrate}.loas")),
            latm_stream,
        )?;
        for (mtu, _, stream, fragmented) in transports {
            println!("AAC {bitrate}, MTU {mtu}: {fragmented}/{frames} access units fragmented");
            std::fs::write(
                std::path::Path::new(&path).join(format!("{bitrate}-mtu-{mtu}.loas")),
                stream,
            )?;
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
