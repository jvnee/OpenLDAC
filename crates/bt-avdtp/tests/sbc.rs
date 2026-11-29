use bt_avdtp::{
    Capability, Error,
    a2dp::{MediaError, RtpStream, SbcConfig},
};

fn capabilities(codec: &[u8]) -> [Capability<'_>; 2] {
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
fn selects_fixed_48_khz_sbc_from_the_peer_capabilities() {
    let peer = capabilities(&[0, 0, 0x17, 0x15, 2, 53]);
    let standard = SbcConfig::select(&peer, false).unwrap();
    assert_eq!(standard.capability(), [0, 0, 0x11, 0x15, 51, 51]);
    assert_eq!(standard.frame_bytes(), 115);
    let xq = SbcConfig::select(&peer, true).unwrap();
    assert_eq!(xq.capability(), [0, 0, 0x14, 0x15, 38, 38]);
    assert_eq!(xq.frame_bytes(), 164);
}

#[test]
fn rejects_xq_when_the_headset_cannot_use_the_required_mode_or_bitpool() {
    for bytes in [
        [0, 0, 0x11, 0x15, 2, 53],
        [0, 0, 0x17, 0x15, 2, 32],
        [0, 0, 0x27, 0x15, 2, 53],
    ] {
        assert_eq!(
            SbcConfig::select(&capabilities(&bytes), true),
            Err(Error::UnsupportedCodec)
        );
    }
}

#[test]
fn rtp_carries_whole_sbc_frames_and_advances_by_samples() {
    let mut rtp = RtpStream::new(0, 0, 1);
    let mut frames = [0; 230];
    frames[0] = 0x9c;
    frames[115] = 0x9c;
    let first = rtp.sbc_transport_packet(&frames, 115, 250).unwrap();
    assert_eq!(first[12], 2);
    assert_eq!(&first[13..], &frames);
    assert_eq!(
        rtp.sbc_transport_packet(&frames, 115, 220),
        Err(MediaError::Mtu)
    );
    let second = rtp.sbc_transport_packet(&frames, 115, 250).unwrap();
    assert_eq!(&second[2..8], &[0, 1, 0, 0, 1, 0]);
}

#[test]
fn dropped_audio_preserves_source_time_without_skipping_packet_sequence() {
    let mut rtp = RtpStream::new(0, 0, 1);
    let mut frames = [0; 115];
    frames[0] = 0x9c;
    rtp.sbc_transport_packet(&frames, 115, 250).unwrap();
    // Two intervening 128-sample batches were dropped upstream.
    rtp.set_timestamp(384);
    let next = rtp.sbc_transport_packet(&frames, 115, 250).unwrap();
    assert_eq!(&next[2..4], &[0, 1]);
    assert_eq!(&next[4..8], &384_u32.to_be_bytes());
}
