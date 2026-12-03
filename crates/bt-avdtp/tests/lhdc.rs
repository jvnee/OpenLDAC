use bt_avdtp::{Capability, lhdc::LhdcV5Config};
fn select(bytes: &[u8]) -> Result<LhdcV5Config, bt_avdtp::Error> {
    LhdcV5Config::select(&[
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability { category: 7, bytes },
    ])
}
#[test]
fn lhdc_requires_exact_vendor_v5_version_five_ms_and_48_khz() {
    let cap = LhdcV5Config::local_capability();
    let selected = select(&cap).unwrap();
    assert_eq!(selected.bits(), 24);
    assert_eq!(selected.capability()[9], 0xd2);
    let mut only16 = cap;
    only16[9] = 0x14;
    assert_eq!(select(&only16).unwrap().bits(), 16);
    for (index, value) in [
        (0, 0x10),
        (1, 0),
        (2, 0),
        (6, 0x32),
        (8, 4),
        (9, 0x11),
        (10, 1),
        (10, 0x10),
        (12, 1),
    ] {
        let mut bad = cap;
        bad[index] = value;
        assert!(select(&bad).is_err(), "{index}:{value}");
    }
    assert!(select(&cap[..12]).is_err());
    assert!(
        LhdcV5Config::select(&[Capability {
            category: 7,
            bytes: &cap
        }])
        .is_err()
    );
}
#[test]
fn lhdc_frame_boundaries_reject_zero_truncated_and_excess_frames() {
    let config = select(&LhdcV5Config::local_capability()).unwrap();
    let mut frame = vec![0; 252];
    frame[0] = 125;
    assert_eq!(config.frame_count(&frame).unwrap(), 1);
    let mut two = frame.clone();
    two.extend_from_slice(&frame);
    assert_eq!(config.frame_count(&two).unwrap(), 2);
    for bad in [&[][..], &[0, 0][..], &frame[..251], &[125][..]] {
        assert!(config.frame_count(bad).is_err());
    }
    assert!(config.frame_count(&frame.repeat(64)).is_err());
}
#[test]
fn lhdc_rtp_counts_frames_and_preserves_both_sequence_clocks() {
    use bt_avdtp::a2dp::{FixedCodec, RtpStream};
    let config = select(&LhdcV5Config::local_capability()).unwrap();
    let codec = FixedCodec::LhdcV5(config);
    let mut frame = vec![0; 252];
    frame[0] = 125;
    let mut rtp = RtpStream::new(65535, u32::MAX - 239, 1);
    assert!(rtp.fixed_packet(codec, &frame, 240, 313).is_err());
    assert!(rtp.fixed_packet(codec, &frame, 128, 440).is_err());
    let first = rtp.fixed_packet(codec, &frame, 240, 440).unwrap();
    assert_eq!(&first[12..14], &[4, 0]);
    assert_eq!(&first[2..4], &[255, 255]);
    assert_eq!(
        u32::from_be_bytes(first[4..8].try_into().unwrap()),
        u32::MAX - 239
    );
    let second = rtp.fixed_packet(codec, &frame.repeat(2), 480, 895).unwrap();
    assert_eq!(&second[12..14], &[8, 1]);
    assert_eq!(&second[2..4], &[0, 0]);
    assert_eq!(u32::from_be_bytes(second[4..8].try_into().unwrap()), 0);
    assert!(rtp.fixed_packet(codec, &frame.repeat(2), 480, 440).is_err());
    for _ in 0..254 {
        rtp.fixed_packet(codec, &frame, 240, 440).unwrap();
    }
    let wrapped = rtp.fixed_packet(codec, &frame, 240, 440).unwrap();
    assert_eq!(&wrapped[12..14], &[4, 0]);
}
