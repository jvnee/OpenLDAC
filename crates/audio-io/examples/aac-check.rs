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
        for block in 0..100 {
            let mut left = [0.0; 1024];
            let mut right = [0.0; 1024];
            for i in 0..1024 {
                let time = (block * 1024 + i) as f64 / 48_000.0;
                left[i] = (time * std::f64::consts::TAU * 440.0).sin() * 0.1;
                right[i] = (time * std::f64::consts::TAU * 880.0).sin() * 0.1;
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
                frames += 1;
            }
        }
        if frames < 90 {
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
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
