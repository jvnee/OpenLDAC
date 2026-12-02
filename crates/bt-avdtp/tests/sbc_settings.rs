use bt_avdtp::{
    Capability, Error,
    a2dp::{Allocation, FixedCodec, RtpStream, SbcConfig, SbcOptions},
};

fn caps(codec: &[u8]) -> [Capability<'_>; 2] {
    [
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability {
            category: 7,
            bytes: codec,
        },
    ]
}

#[test]
fn negotiates_block_subband_and_allocation_masks() {
    let options = SbcOptions {
        blocks: 4,
        subbands: 4,
        allocation: Allocation::Snr,
        bitpool: 20,
        override_maximum: false,
    };
    let config = SbcConfig::select_with(&caps(&[0, 0, 0x17, 0xff, 2, 53]), false, options).unwrap();
    assert_eq!(config.capability(), [0, 0, 0x11, 0x8a, 2, 53]);
    assert_eq!(config.samples_per_frame(), 16);
    assert_eq!(config.frame_bytes(), 19);
    assert_eq!(
        SbcConfig::select_with(&caps(&[0, 0, 0x17, 0x15, 2, 53]), false, options),
        Err(Error::UnsupportedCodec)
    );
}

#[test]
fn override_only_bypasses_the_advertised_maximum() {
    let mut options = SbcOptions {
        bitpool: 200,
        ..SbcOptions::default()
    };
    let peer = caps(&[0, 0, 0x14, 0xff, 4, 40]);
    let normal = SbcConfig::select_with(&peer, true, options).unwrap();
    assert_eq!(normal.bitpool(), 40);
    assert_eq!(normal.with_bitpool(2).bitpool(), 4);
    options.override_maximum = true;
    let override_mode = SbcConfig::select_with(&peer, true, options).unwrap();
    assert_eq!(override_mode.bitpool(), 128); // Dual-channel upper bound at eight subbands.
    assert_eq!(override_mode.advertised_maximum(), 40);
    assert_eq!(override_mode.capability()[5], 40);
    let limited = override_mode.fit_payload(100).unwrap();
    assert_eq!(limited.maximum_bitpool(), 22); // 12 + 16 * 22 * 2 / 8 = 100.
    assert_eq!(limited.with_bitpool(200).frame_bytes(), 100);
    assert!(override_mode.fit_payload(10).is_err());
}

#[test]
fn explicit_override_can_request_a_larger_negotiated_range() {
    let config = SbcConfig::select_with(
        &caps(&[0, 0, 0x3f, 0xff, 2, 27]),
        false,
        SbcOptions {
            bitpool: 53,
            override_maximum: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(config.capability()[5], 27); // The advertisement remains unchanged.
    assert_eq!(config.configuration_capability()[5], 53);
    assert_eq!(config.with_bitpool(200).configuration_capability()[5], 200);
}

#[test]
fn joint_stereo_override_reaches_250_without_exceeding_the_media_mtu() {
    let options = SbcOptions {
        bitpool: 250,
        override_maximum: true,
        ..SbcOptions::default()
    };
    let config = SbcConfig::select_with(&caps(&[0, 0, 0x11, 0xff, 2, 53]), false, options).unwrap();
    assert_eq!(config.bitpool(), 250);
    assert_eq!(config.capability()[5], 53);
    assert_eq!(config.frame_bytes(), 513);
    assert_eq!(config.fit_payload(662).unwrap().maximum_bitpool(), 250);
    let mut rtp = RtpStream::new(0, 0, 1);
    let mut frame = vec![0; 513];
    frame[0] = 0x9c;
    let packet = rtp
        .fixed_packet(FixedCodec::Sbc(config), &frame, 128, 675)
        .unwrap();
    assert_eq!(packet.len(), 526);
}

#[test]
fn live_bitpool_changes_keep_the_rtp_clock_continuous() {
    let config = SbcConfig::select_with(
        &caps(&[0, 0, 0x11, 0xff, 2, 53]),
        false,
        SbcOptions::default(),
    )
    .unwrap();
    let mut rtp = RtpStream::new(7, 0, 1);
    for (index, bitpool) in [51, 20, 53, 2].into_iter().enumerate() {
        let current = config.with_bitpool(bitpool);
        let mut frame = vec![0; current.frame_bytes()];
        frame[0] = 0x9c;
        let packet = rtp
            .fixed_packet(FixedCodec::Sbc(current), &frame, 128, 675)
            .unwrap();
        assert_eq!(
            u32::from_be_bytes(packet[4..8].try_into().unwrap()),
            index as u32 * 128
        );
        assert_eq!(
            u16::from_be_bytes(packet[2..4].try_into().unwrap()),
            7 + index as u16
        );
    }
}

#[test]
fn shorter_frames_advance_the_correct_sample_clock() {
    let config = SbcConfig::select_with(
        &caps(&[0, 0, 0x14, 0xff, 2, 53]),
        true,
        SbcOptions {
            blocks: 8,
            allocation: Allocation::Snr,
            bitpool: 38,
            ..SbcOptions::default()
        },
    )
    .unwrap();
    assert_eq!(config.frame_bytes(), 88);
    assert_eq!(config.samples_per_frame(), 64);
    let mut data = [0; 88];
    data[0] = 0x9c;
    let mut rtp = RtpStream::new(0, 0, 1);
    rtp.fixed_packet(FixedCodec::Sbc(config), &data, 64, 101)
        .unwrap();
    let next = rtp
        .fixed_packet(FixedCodec::Sbc(config), &data, 64, 101)
        .unwrap();
    assert_eq!(&next[2..8], &[0, 1, 0, 0, 0, 64]);
}

#[test]
fn malformed_controls_do_not_change_the_encoder_shape() {
    let valid = "990 24 manual sbc 16 8 loudness 53 0";
    assert_eq!(SbcOptions::from_control(valid).unwrap().bitpool, 53);
    for malformed in [
        "990 24 manual sbc 3 8 loudness 53 0",
        "990 24 manual sbc 16 6 loudness 53 0",
        "990 24 manual sbc 16 8 loudness 251 1",
        "990 24 manual sbc 16 8 loudness 53 1 extra",
    ] {
        assert_eq!(SbcOptions::from_control(malformed), None);
    }
}
