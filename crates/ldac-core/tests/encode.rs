use ldac_core::{
    Channels, Frame, Rate,
    encode::{Quality, Stereo48},
};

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
