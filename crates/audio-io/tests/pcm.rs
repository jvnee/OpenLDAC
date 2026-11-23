use audio_io::{PcmDepth, PcmFormat};

#[test]
fn stereo_pcm_keeps_channel_order_and_uses_the_full_signed_range() {
    let data: Vec<_> = [i16::MIN, i16::MAX, 8192, -8192]
        .into_iter()
        .flat_map(i16::to_le_bytes)
        .collect();
    assert_eq!(
        PcmFormat::Signed16
            .frames(&data)
            .unwrap()
            .collect::<Vec<_>>(),
        [[-1.0, 32767.0 / 32768.0], [0.25, -0.25]]
    );
    assert!(PcmFormat::Signed16.frames(&data[..data.len() - 1]).is_err());
}

#[test]
fn float_pcm_clips_and_replaces_nonfinite_samples_with_silence() {
    let data: Vec<_> = [f32::NAN, -1.25, 0.125, f32::INFINITY]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(
        PcmFormat::Float32
            .frames(&data)
            .unwrap()
            .collect::<Vec<_>>(),
        [[0.0, -1.0], [0.125, 0.0]]
    );
}

#[test]
fn accepts_packed_24_bit_and_32_bit_integer_stereo() {
    let pcm24 = [0, 0, 0x80, 0xff, 0xff, 0x7f, 0, 0, 0x40, 0, 0, 0xc0];
    assert_eq!(
        PcmFormat::Signed24
            .frames(&pcm24)
            .unwrap()
            .collect::<Vec<_>>(),
        [[-1.0, 8_388_607.0 / 8_388_608.0], [0.5, -0.5]]
    );
    let pcm32: Vec<_> = [i32::MIN, i32::MAX, 1 << 30, -(1 << 30)]
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect();
    assert_eq!(
        PcmFormat::Signed32
            .frames(&pcm32)
            .unwrap()
            .collect::<Vec<_>>(),
        [[-1.0, 2_147_483_647.0 / 2_147_483_648.0], [0.5, -0.5]]
    );
}

#[test]
fn selected_depth_rounds_to_the_pcm_grid_and_saturates_at_full_scale() {
    for bits in [16, 24, 32] {
        let depth = PcmDepth::from_bits(bits).unwrap();
        let step = 2_f64.powi(1 - i32::from(bits));
        assert_eq!(depth.bits(), bits);
        assert_eq!(depth.quantize(0.25 * step), 0.0);
        assert_eq!(depth.quantize(0.75 * step), step);
        assert_eq!(depth.quantize(-0.75 * step), -step);
        assert_eq!(depth.quantize(1.0), 1.0 - step);
        assert_eq!(depth.quantize(-1.0), -1.0);
    }
    assert!(PcmDepth::from_bits(20).is_none());
}

#[test]
fn higher_depth_keeps_samples_that_round_to_silence_in_lower_modes() {
    let sample = 2_f64.powi(-25);
    assert_eq!(PcmDepth::Bits16.quantize(sample), 0.0);
    assert_eq!(PcmDepth::Bits24.quantize(sample), 0.0);
    assert_eq!(PcmDepth::Bits32.quantize(sample), sample);
}
