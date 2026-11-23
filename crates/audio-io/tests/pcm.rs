use audio_io::PcmFormat;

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
