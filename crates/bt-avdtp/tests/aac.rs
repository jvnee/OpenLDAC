use bt_avdtp::{Capability, a2dp::RtpStream, aac::AacConfig};

#[test]
fn complete_aac_budget_accounts_for_rtp_and_long_latm_lengths() {
    use bt_avdtp::aac::AacFrameBudget;
    let config = config(&[0, 2, 0x40, 0, 0x84, 0, 0, 0]).unwrap();
    for mtu in [220, 440, 672, 895] {
        let budget = AacFrameBudget::for_mtu(mtu, 256_000).unwrap();
        let bytes = budget.maximum_raw_bytes();
        assert!(config.latm(&vec![1; bytes]).unwrap().len() + 12 <= usize::from(mtu));
        assert!(config.latm(&vec![1; bytes + 1]).unwrap().len() + 12 > usize::from(mtu));
        assert!(budget.bitrate() <= 256_000);
        assert!(u64::from(budget.bitrate()) * 1024 <= bytes as u64 * 8 * 48_000);
    }
    assert_eq!(
        AacFrameBudget::for_mtu(440, 256_000).unwrap().bitrate(),
        157_000
    );
    assert_eq!(
        AacFrameBudget::for_mtu(895, 256_000).unwrap().bitrate(),
        256_000
    );
    assert_eq!(
        AacFrameBudget::for_mtu(895, 128_000).unwrap().bitrate(),
        128_000
    );
    assert!(AacFrameBudget::for_mtu(48, 256_000).is_err());
    assert!(AacFrameBudget::for_mtu(440, 0).is_err());
}

fn config(bytes: &[u8]) -> Result<AacConfig, bt_avdtp::Error> {
    AacConfig::select(&[
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability { category: 7, bytes },
    ])
}
#[test]
fn aac_selects_only_supported_lc_rate_channels_and_bitrate() {
    let selected = config(&[0, 2, 0xc0, 1, 0x8c, 0x84, 0xe2, 0]).unwrap();
    assert_eq!(selected.bitrate(), 320_000);
    assert_eq!(selected.capability(), [0, 2, 0x40, 0, 0x84, 4, 0xe2, 0]);
    let caps = [
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability {
            category: 7,
            bytes: &[0, 2, 0xc0, 1, 0x8c, 0x84, 0xe2, 0],
        },
    ];
    assert_eq!(
        AacConfig::select_with_ceiling(&caps, 192_000)
            .unwrap()
            .bitrate(),
        192_000
    );
    assert_eq!(
        AacConfig::select_with_ceiling(&caps, 256_000)
            .unwrap()
            .bitrate(),
        256_000
    );
    assert!(AacConfig::select_with_ceiling(&caps, 64_000).is_err());
    assert_eq!(
        config(&[0, 2, 0x80, 0, 0x84, 1, 0xf4, 0])
            .unwrap()
            .bitrate(),
        128_000
    );
    assert!(config(&[0, 2, 0x20, 0, 0x84, 0, 0, 0]).is_err());
    assert!(config(&[0, 2, 0x40, 0, 0x44, 0, 0, 0]).is_err());
    assert!(config(&[0, 2, 0x40, 0, 0x88, 0, 0, 0]).is_err());
    assert!(config(&[0, 2, 0x40, 0, 0x84, 0, 0x80, 0]).is_err());
}
#[test]
fn latm_repeats_config_and_preserves_long_payload_lengths() {
    let c = config(&[0, 2, 0x40, 0, 0x84, 0, 0, 0]).unwrap();
    for size in [1, 254, 255, 256, 510, 8192] {
        let raw: Vec<_> = (0..size).map(|n| n as u8).collect();
        let encoded = c.latm(&raw).unwrap();
        let mut bit = 0;
        let mut read = |width| {
            let mut value = 0;
            for _ in 0..width {
                value = (value << 1) | u32::from((encoded[bit / 8] >> (7 - bit % 8)) & 1);
                bit += 1;
            }
            value
        };
        assert_eq!(read(1), 0);
        assert_eq!(read(1), 0);
        assert_eq!(read(1), 1);
        assert_eq!(read(13), 0);
        assert_eq!(read(16), 0x1190);
        assert_eq!(read(3), 0);
        assert_eq!(read(8), 255);
        assert_eq!(read(2), 0);
        let mut length = 0;
        loop {
            let byte = read(8);
            length += byte as usize;
            if byte < 255 {
                break;
            }
        }
        assert_eq!(length, size);
        for byte in raw {
            assert_eq!(read(8), u32::from(byte));
        }
    }
    assert!(c.latm(&[]).is_err());
    assert!(c.latm(&[0; 8193]).is_err());
}

#[test]
fn latm_can_reuse_the_previous_stream_configuration_without_reinitializing() {
    let config = config(&[0, 2, 0x80, 0, 0x84, 0, 0, 0]).unwrap();
    let raw = [0x11, 0x22, 0x33];
    let packet = config.latm_reusing_config(&raw).unwrap();
    let mut bit = 0;
    let mut read = |width| {
        let mut value = 0;
        for _ in 0..width {
            value = (value << 1) | u32::from((packet[bit / 8] >> (7 - bit % 8)) & 1);
            bit += 1;
        }
        value
    };
    assert_eq!(read(1), 1);
    assert_eq!(read(8), 3);
    for byte in raw {
        assert_eq!(read(8), u32::from(byte));
    }
}
#[test]
fn aac_fragments_keep_timestamp_and_mark_only_last_packet() {
    let mut rtp = RtpStream::new(65535, u32::MAX - 500, 1);
    let packets = rtp.aac_packets(&[42; 700], 100).unwrap();
    assert_eq!(packets.len(), 8);
    for (i, p) in packets.iter().enumerate() {
        assert!(p.len() <= 100);
        assert_eq!(p[1] & 0x80, if i == 7 { 0x80 } else { 0 });
        assert_eq!(
            u16::from_be_bytes(p[2..4].try_into().unwrap()),
            65535_u16.wrapping_add(i as u16)
        );
        assert_eq!(
            u32::from_be_bytes(p[4..8].try_into().unwrap()),
            u32::MAX - 500
        );
    }
    let next = rtp.aac_packets(&[1], 100).unwrap();
    assert_eq!(u32::from_be_bytes(next[0][4..8].try_into().unwrap()), 523);
    assert!(rtp.aac_packets(&[1], 12).is_err());
}
