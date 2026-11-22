use std::f64::consts::PI;

use ldac_core::{Rate, mdct::Analysis};

#[test]
fn lapped_transform_preserves_impulse_position_across_frames() {
    for rate in [Rate::Hz44100, Rate::Hz48000, Rate::Hz88200, Rate::Hz96000] {
        let n = usize::from(rate.samples_per_channel());
        let mut analysis = Analysis::new(rate);
        let mut pcm = vec![0.0; n];
        pcm[n / 3] = 1.0;
        let mut spectrum = vec![0.0; n];
        for position in [n + n / 3, n / 3] {
            analysis.transform(&pcm, &mut spectrum).unwrap();
            let size = n as f64;
            let phase = PI * (position as f64 + 0.5) / size;
            for (bin, value) in spectrum.iter().enumerate() {
                let expected =
                    (1.0 - phase.cos()) / size * ((phase + PI / 2.0) * (bin as f64 + 0.5)).cos();
                assert!((value - expected).abs() < 1e-12, "{rate:?}, bin {bin}");
            }
            pcm.fill(0.0);
        }
        analysis.transform(&pcm, &mut spectrum).unwrap();
        assert!(spectrum.iter().all(|&bin| bin == 0.0));
    }
}

#[test]
fn matches_reference_butterfly_bins_for_two_hops() {
    // Evaluated in f64 using the AOSP MDCT butterfly and tables at eeee1a3.
    for (rate, expected) in [
        (
            Rate::Hz48000,
            [
                -0.000012312891,
                0.000042433298,
                0.020442564469,
                -0.003992408687,
                -0.000553708355,
            ],
        ),
        (
            Rate::Hz96000,
            [
                -0.000000591180,
                0.000000607972,
                -0.027623847228,
                -0.000020882510,
                -0.000029069485,
            ],
        ),
    ] {
        let n = usize::from(rate.samples_per_channel());
        let input: Vec<_> = (0..2 * n)
            .map(|i| (((17 * i + 3) % 31) as f64 - 15.0) / 16.0)
            .collect();
        let mut analysis = Analysis::new(rate);
        let mut spectrum = vec![0.0; n];
        for hop in input.chunks_exact(n) {
            analysis.transform(hop, &mut spectrum).unwrap();
        }
        for (i, target) in [0, 1, 17, n / 2, n - 1].into_iter().zip(expected) {
            assert!((spectrum[i] - target).abs() < 1e-12, "{rate:?}, bin {i}");
        }
    }
}

#[test]
fn invalid_blocks_leave_the_overlap_and_output_intact() {
    let mut analysis = Analysis::new(Rate::Hz48000);
    let mut input = [0.0; 128];
    let mut output = [1.0; 128];
    input[3] = f64::NAN;
    assert!(analysis.transform(&input, &mut output).is_err());
    assert!(analysis.transform(&input[..127], &mut output).is_err());
    input[3] = 1.0;
    assert!(analysis.transform(&input, &mut output[..127]).is_err());
    assert_eq!(output, [1.0; 128]);

    analysis.transform(&[0.0; 128], &mut output).unwrap();
    assert_eq!(output, [0.0; 128]);
}
