use ldac_core::{
    Channels, Frame, Rate,
    encode::{Quality, Stereo, Stereo48},
};

#[test]
fn uses_the_native_hop_and_frame_header_at_each_rate() {
    for rate in [Rate::Hz44100, Rate::Hz48000, Rate::Hz88200, Rate::Hz96000] {
        let hop = usize::from(rate.samples_per_channel());
        let pcm = (0..hop)
            .map(|index| (index as f64 * 0.11).sin() * 0.25)
            .collect::<Vec<_>>();
        for mode in [Quality::Kbps330, Quality::Kbps660, Quality::Kbps990] {
            let mut encoder = Stereo::new(rate, mode);
            assert!(encoder.encode(&pcm[..hop - 1], &pcm).is_err());
            let encoded = encoder.encode(&pcm, &pcm).unwrap();
            let (frame, remaining) = Frame::read(&encoded).unwrap();
            assert!(remaining.is_empty());
            assert_eq!(frame.header.rate(), rate);
            assert_eq!(frame.header.channels(), Channels::Stereo);
            assert_eq!(encoded.len(), mode.frame_bytes());
        }
    }
}

#[test]
fn writes_complete_frames_at_each_supported_bitrate() {
    for (quality, length) in [(Quality::Kbps660, 220), (Quality::Kbps990, 330)] {
        let mut encoder = Stereo48::new(quality);
        let mut tone = [0.0; 128];
        tone[64] = 0.25;
        for (left, right) in [(&tone, &[0.0; 128]), (&[0.0; 128], &tone), (&tone, &tone)] {
            let data = encoder.encode(left, right).unwrap();
            let (frame, tail) = Frame::read(&data).unwrap();
            assert!(tail.is_empty());
            assert_eq!(data.len(), length);
            assert_eq!(frame.header.rate(), Rate::Hz48000);
            assert_eq!(frame.header.channels(), Channels::Stereo);
            // Twelve bands, no extension, gradient mode zero.
            assert_eq!(frame.payload[0], 0b1010_0000);
        }
    }
}

#[test]
fn invalid_pcm_never_advances_one_channel() {
    let mut encoder = Stereo48::new(Quality::Kbps660);
    let mut clean = Stereo48::new(Quality::Kbps660);
    let signal = [0.25; 128];
    for invalid in [f64::NAN, f64::INFINITY, 1.5] {
        assert!(encoder.encode(&signal, &[invalid; 128]).is_err());
    }
    assert_eq!(
        encoder.encode(&[0.0; 128], &signal),
        clean.encode(&[0.0; 128], &signal)
    );
}

#[test]
fn changing_quality_preserves_the_lapped_sample_history() {
    let mut changed = Stereo48::new(Quality::Kbps660);
    let mut constant = Stereo48::new(Quality::Kbps990);
    let mut signal = [0.0; 128];
    signal[31] = 0.25;
    let silent = [0.0; 128];
    changed.encode(&signal, &silent).unwrap();
    constant.encode(&signal, &silent).unwrap();
    changed.set_quality(Quality::Kbps990);
    let switched = changed.encode(&silent, &silent).unwrap();
    assert_eq!(switched.len(), 330);
    assert_eq!(switched, constant.encode(&silent, &silent).unwrap());
}

#[test]
fn mobile_profile_fits_its_frame_even_at_full_scale() {
    let mut encoder = Stereo48::new(Quality::Kbps330);
    let pcm: [f64; 128] = std::array::from_fn(|index| if index % 3 == 0 { -1.0 } else { 1.0 });
    for _ in 0..2 {
        let bytes = encoder.encode(&pcm, &pcm).unwrap();
        let (frame, rest) = Frame::read(&bytes).unwrap();
        assert!(rest.is_empty());
        assert_eq!(bytes.len(), 110);
        assert_eq!(frame.payload[0] >> 4, 8); // Ten coded bands.
    }
}
