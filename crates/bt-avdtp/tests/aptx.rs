use bt_avdtp::{
    Capability, Error,
    a2dp::{FixedCodec, MediaError, RtpStream},
};

#[test]
fn negotiates_only_the_advertised_48_khz_stereo_variant() {
    let classic = [0, 0xff, 0x4f, 0, 0, 0, 1, 0, 0x32];
    let hd = [0, 0xff, 0xd7, 0, 0, 0, 0x24, 0, 0x32, 0, 0, 0, 0];
    for (bytes, high_def) in [(classic.as_slice(), false), (hd.as_slice(), true)] {
        let mut caps = [
            Capability {
                category: 1,
                bytes: &[],
            },
            Capability { category: 7, bytes },
        ];
        let config = FixedCodec::select_aptx(&caps, high_def)
            .unwrap()
            .capability();
        assert_eq!(&config[..8], &bytes[..8]);
        assert_eq!(config[8], 0x12);
        assert_eq!(
            FixedCodec::select_aptx(&caps, !high_def),
            Err(Error::UnsupportedCodec)
        );
        let mut only_44k = bytes.to_vec();
        only_44k[8] = 0x22;
        caps[1].bytes = &only_44k;
        assert_eq!(
            FixedCodec::select_aptx(&caps, high_def),
            Err(Error::UnsupportedCodec)
        );
    }
}

#[test]
fn classic_sends_raw_audio_and_hd_sends_rtp_with_sample_timestamps() {
    let mut rtp = RtpStream::new(5, 0, 1);
    let classic = [0x12; 128];
    assert_eq!(
        rtp.fixed_packet(FixedCodec::Aptx { hd: false }, &classic, 128, 128)
            .unwrap(),
        classic
    );

    let hd = FixedCodec::Aptx { hd: true };
    let frames = [0x21; 192];
    assert_eq!(
        rtp.fixed_packet(hd, &frames, 128, 203),
        Err(MediaError::Mtu)
    );
    assert_eq!(
        rtp.fixed_packet(hd, &frames[..191], 128, 204),
        Err(MediaError::Frames)
    );
    let first = rtp.fixed_packet(hd, &frames, 128, 204).unwrap();
    assert_eq!(&first[..12], &[0x80, 96, 0, 5, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(&first[12..], &frames);
    let second = rtp.fixed_packet(hd, &frames, 128, 204).unwrap();
    assert_eq!(&second[2..8], &[0, 6, 0, 0, 0, 128]);
}
