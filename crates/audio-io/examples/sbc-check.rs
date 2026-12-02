#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use bt_avdtp::{
        Capability,
        a2dp::{FixedCodec, SbcConfig, SbcOptions},
    };
    let root = std::env::args().nth(1).ok_or("provide output directory")?;
    std::fs::create_dir_all(&root)?;
    for xq in [false, true] {
        for pool in [2, 27, 35, 38, 51, 53, 61] {
            let config = SbcConfig::select_with(
                &[
                    Capability {
                        category: 1,
                        bytes: &[],
                    },
                    Capability {
                        category: 7,
                        bytes: &[0, 0, 0x15, 0x15, 2, 53],
                    },
                ],
                xq,
                SbcOptions {
                    bitpool: pool,
                    override_maximum: true,
                    ..Default::default()
                },
            )
            .map_err(|e| format!("SBC test configuration: {e:?}"))?;
            let mut encoder = audio_io::fixed_encoder::FixedEncoder::new(FixedCodec::Sbc(config))?;
            let mut output = Vec::new();
            for block in 0..400 {
                let mut left = [0.0; 128];
                let mut right = [0.0; 128];
                for i in 0..128 {
                    let time = (block * 128 + i) as f64 / 48_000.0;
                    left[i] = (time * std::f64::consts::TAU * 440.0).sin() * 0.1;
                    right[i] = (time * std::f64::consts::TAU * 880.0).sin() * 0.1;
                }
                encoder.append(&left, &right, &mut output)?;
            }
            std::fs::write(
                std::path::Path::new(&root)
                    .join(format!("{}-{pool}.sbc", if xq { "dual" } else { "joint" })),
                output,
            )?;
        }
    }
    println!("Generated 14 independent SBC decoder fixtures");
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
