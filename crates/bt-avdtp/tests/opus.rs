use bt_avdtp::{
    Capability, Error,
    a2dp::{FixedCodec, MediaError, OpusVariant, RtpStream},
};

#[test]
fn peer_capability_queries_report_the_selected_opus_format() {
    let mut source = bt_avdtp::Source::new(1).unwrap();
    let codec = FixedCodec::Opus(OpusVariant::Android).capability();
    source.set_configuration(2, &codec).unwrap();
    let reply = source
        .answer_stream_command(&[0x50, 2, 4])
        .unwrap()
        .unwrap();
    assert_eq!(&reply[..6], &[0x52, 2, 1, 0, 7, 9]);
    assert_eq!(&reply[6..], codec);
}

#[test]
fn source_advertises_opus_even_before_configuration_and_cannot_change_mid_transaction() {
    let mut source = bt_avdtp::Source::new(1).unwrap();
    let codec = FixedCodec::Opus(OpusVariant::PipeWire).capability();
    source.advertise_codec(&codec).unwrap();
    source.discover().unwrap();
    let reply = source
        .answer_stream_command(&[0x50, 12, 4])
        .unwrap()
        .unwrap();
    let mut advertised = codec.clone();
    advertised[9] = 0;
    assert_eq!(&reply[6..], advertised);
    assert_eq!(codec[9], 1);
    assert_eq!(source.advertise_codec(&codec), Err(Error::Busy));
}

#[test]
fn android_requires_48k_stereo_and_twenty_millisecond_frames() {
    let mut bytes = [0, 0xff, 0xe0, 0, 0, 0, 1, 0, 0x92];
    let choose = |bytes: &[u8]| {
        FixedCodec::select_opus(
            &[
                Capability {
                    category: 1,
                    bytes: &[],
                },
                Capability { category: 7, bytes },
            ],
            OpusVariant::Android,
        )
    };
    assert_eq!(choose(&bytes).unwrap().capability(), bytes);
    for unsupported in [0x12, 0x89, 0x91] {
        bytes[8] = unsupported;
        assert_eq!(choose(&bytes), Err(Error::UnsupportedCodec));
    }
    assert_eq!(choose(&bytes[..8]), Err(Error::UnsupportedCodec));
}

#[test]
fn pipewire_selects_a_single_coupled_stereo_stream_with_no_return_channel() {
    let mut bytes = [0; 26];
    bytes[..8].copy_from_slice(&[0, 0xff, 0xf1, 5, 0, 0, 5, 0x10]);
    bytes[8] = 2;
    bytes[14] = 8; // 20 ms; the bitrate cap of zero means unrestricted.
    let choose = |bytes: &[u8]| {
        FixedCodec::select_opus(
            &[
                Capability {
                    category: 1,
                    bytes: &[],
                },
                Capability { category: 7, bytes },
            ],
            OpusVariant::PipeWire,
        )
    };
    let selected = choose(&bytes).unwrap().capability();
    assert_eq!(&selected[8..17], &[2, 1, 3, 0, 0, 0, 8, 250, 0]);
    assert_eq!(&selected[17..], &[0; 9]);
    bytes[15] = 249; // Less than our fixed 256,000 bits/s.
    assert_eq!(choose(&bytes), Err(Error::UnsupportedCodec));
    bytes[15] = 250;
    bytes[8] = 1;
    assert_eq!(choose(&bytes), Err(Error::UnsupportedCodec));
}

#[test]
fn opus_has_one_unfragmented_frame_and_a_960_sample_rtp_clock() {
    let codec = FixedCodec::Opus(OpusVariant::Android);
    let mut rtp = RtpStream::new(65535, u32::MAX - 479, 1);
    let audio = [0x42; 640];
    assert_eq!(
        rtp.fixed_packet(codec, &audio, 960, 652),
        Err(MediaError::Mtu)
    );
    assert_eq!(
        rtp.fixed_packet(codec, &audio, 128, 672),
        Err(MediaError::Frames)
    );
    assert_eq!(
        rtp.fixed_packet(codec, &[0; 1280], 1920, 1400),
        Err(MediaError::Frames)
    );
    let first = rtp.fixed_packet(codec, &audio, 960, 672).unwrap();
    assert_eq!(&first[..4], &[0x80, 96, 255, 255]);
    assert_eq!(first[12], 1);
    assert_eq!(&first[13..], &audio);
    let next = rtp.fixed_packet(codec, &audio, 960, 672).unwrap();
    assert_eq!(&next[2..8], &[0, 0, 0, 0, 1, 224]);
}
