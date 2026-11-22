use ldac_core::{Rate, spectrum::normalize};

#[test]
fn normalizes_each_quantization_unit_independently() {
    let mut spectrum = [0.0; 128];
    spectrum[..4].copy_from_slice(&[0.25, -0.125, 0.0625, -0.100]);
    spectrum[96] = 0.5;
    let mut factors = [u8::MAX; 26];
    normalize(Rate::Hz48000, &mut spectrum, &mut factors).unwrap();
    assert_eq!(&factors[..4], &[29, 27, 0, 0]);
    assert_eq!(
        &spectrum[..8],
        &[0.5, -0.25, 0.5, -0.8, -0.75, 0.0, -0.75, 0.0]
    );
    assert_eq!(factors[24], 30);
    assert_eq!(spectrum[96], 0.5);
    assert_eq!(spectrum[112], -0.75);
}

#[test]
fn uses_the_full_256_bin_layout_and_rejects_non_finite_input() {
    let mut spectrum = [0.0; 256];
    spectrum[255] = -0.375;
    let mut factors = [u8::MAX; 34];
    normalize(Rate::Hz96000, &mut spectrum, &mut factors).unwrap();
    assert_eq!(&factors[32..], &[0, 29]);
    assert_eq!(spectrum[224], -0.75);
    assert_eq!(spectrum[255], -0.75);

    spectrum[255] = f64::INFINITY;
    factors.fill(u8::MAX);
    assert!(normalize(Rate::Hz96000, &mut spectrum, &mut factors).is_err());
    assert_eq!(factors, [u8::MAX; 34]);
    assert_eq!(spectrum[255], f64::INFINITY);
    assert!(normalize(Rate::Hz48000, &mut spectrum, &mut factors).is_err());
}
