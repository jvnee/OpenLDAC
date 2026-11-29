use bt_avdtp::a2dp::{LdacClip, MediaError, RtpStream, ldac_stereo};
use bt_avdtp::{Error, Source, Stage};
use bt_hci::acl::{AclLink, fragment};
use bt_l2cap::{AVDTP_PSM, Channel, Frame, encode_frame};
use ldac_core::encode::{Quality, Stereo48};
use ldac_core::{Channels, Header, Rate};

#[test]
fn peer_discover_keeps_our_pending_transaction_and_validates_its_payload() {
    let mut source = Source::new(2).unwrap();
    assert_eq!(source.discover().unwrap(), [0, 1]);
    assert_eq!(
        source.answer_stream_command(&[0x10, 1]).unwrap(),
        Some(vec![0x12, 1, 8, 0])
    );
    assert_eq!(source.discovered(&[2, 1, 4, 8]).unwrap(), [1]);
    assert_eq!(
        source.answer_stream_command(&[0x20, 1, 0]).unwrap(),
        Some(vec![0x23, 1, 0x11])
    );
    assert_eq!(
        source.answer_stream_command(&[0x24, 1]),
        Err(Error::Fragmented)
    );
    assert_eq!(source.answer_stream_command(&[0x22, 1]).unwrap(), None);
}

#[test]
fn peer_can_query_our_ldac_source_while_our_discover_is_pending() {
    let mut source = Source::new(1).unwrap();
    source.discover().unwrap();
    for signal in [2, 12] {
        assert_eq!(
            source.answer_stream_command(&[0x30, signal, 4]).unwrap(),
            Some(vec![
                0x32, signal, 1, 0, 7, 10, 0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x3c, 1,
            ])
        );
    }
    assert_eq!(
        source.answer_stream_command(&[0x40, 2, 8]).unwrap(),
        Some(vec![0x43, 2, 0x12])
    );
    assert_eq!(
        source.answer_stream_command(&[0x40, 2, 4, 0]).unwrap(),
        Some(vec![0x43, 2, 0x11])
    );
    assert_eq!(source.discovered(&[2, 1, 4, 8]).unwrap(), [1]);
}

fn receive(link: &mut AclLink, wire: &[u8]) -> Vec<u8> {
    let mut complete = None;
    for packet in fragment(0x000b, wire, 8).unwrap() {
        assert!(complete.is_none());
        complete = link.receive(&packet).unwrap();
    }
    complete.unwrap()
}

fn configure_channel(local: u16, remote: u16) -> Channel {
    let mut channel = Channel::new(AVDTP_PSM, local, 1000, 1).unwrap();
    let mut link = AclLink::new(0x000b).unwrap();
    let [local_lo, local_hi] = local.to_le_bytes();
    let [remote_lo, remote_hi] = remote.to_le_bytes();
    let request = channel.connect().unwrap();
    assert_eq!(
        Frame::parse(&request).unwrap().payload,
        &[2, 1, 4, 0, 0x19, 0, local_lo, local_hi]
    );

    let both = encode_frame(
        1,
        &[
            3, 1, 8, 0, remote_lo, remote_hi, local_lo, local_hi, 0, 0, 0, 0, 4, 15, 8, 0,
            local_lo, local_hi, 0, 0, 1, 2, 0xa0, 2,
        ],
    )
    .unwrap();
    let outgoing = channel.on_signalling(&receive(&mut link, &both)).unwrap();
    assert_eq!(outgoing.len(), 2);
    assert_eq!(
        Frame::parse(&outgoing[0]).unwrap().payload,
        &[4, 2, 8, 0, remote_lo, remote_hi, 0, 0, 1, 2, 0xe8, 3]
    );
    assert_eq!(
        Frame::parse(&outgoing[1]).unwrap().payload,
        &[
            5, 15, 10, 0, remote_lo, remote_hi, 0, 0, 0, 0, 1, 2, 0xa0, 2
        ]
    );
    assert!(!channel.is_open());

    let response = encode_frame(1, &[5, 2, 6, 0, local_lo, local_hi, 0, 0, 0, 0]).unwrap();
    assert!(channel.on_signalling(&response).unwrap().is_empty());
    assert!(channel.is_open());
    assert_eq!(channel.remote_mtu(), Some(672));
    channel
}

#[test]
fn negotiates_a_single_ldac_stream_over_distinct_l2cap_channels() {
    let control = configure_channel(0x40, 0x61);
    let mut source = Source::new(1).unwrap();
    assert_eq!(source.discover().unwrap(), [0x00, 0x01]);
    let endpoints = source
        .discovered(&[0x02, 0x01, 0x08, 0, 0x0e, 8, 0x10, 8])
        .unwrap();
    assert_eq!(endpoints, [4]);

    let request = source.get_capabilities(4).unwrap();
    let request = control.send(&request).unwrap();
    assert_eq!(Frame::parse(&request).unwrap().cid, 0x61);
    assert_eq!(Frame::parse(&request).unwrap().payload, &[0x10, 0x02, 0x10]);
    let caps = [
        0x12, 2, 1, 0, 7, 10, 0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x34, 1,
    ];
    let frame = encode_frame(0x40, &caps).unwrap();
    let mut acl = AclLink::new(0x000b).unwrap();
    let received = receive(&mut acl, &frame);
    let capabilities = source
        .capabilities(control.receive(&received).unwrap())
        .unwrap();
    assert!(ldac_stereo(&capabilities, 88_200).is_err());
    let selected = ldac_stereo(&capabilities, 96_000).unwrap();

    assert_eq!(
        source.set_configuration(4, &selected).unwrap(),
        [
            0x20, 3, 0x10, 4, 1, 0, 7, 10, 0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 4, 1,
        ]
    );
    assert_eq!(
        source.acknowledge(&[0x32, 3]),
        Err(Error::UnexpectedResponse)
    );
    source.acknowledge(&[0x22, 3]).unwrap();
    assert_eq!(source.open().unwrap(), [0x30, 6, 0x10]);
    source.acknowledge(&[0x32, 6]).unwrap();
    assert_eq!(source.start(), Err(Error::UnexpectedState));

    let media = configure_channel(0x41, 0x62);
    source.media_connected().unwrap();
    assert_eq!(source.start().unwrap(), [0x40, 7, 0x10]);
    source.acknowledge(&[0x42, 7]).unwrap();
    assert_eq!(source.stage(), Stage::Streaming);
    let mut rtp = RtpStream::new(7, 0, 42);
    let media_packet = rtp
        .ldac_packet(&[&[1, 2, 3]], 128, media.remote_mtu().unwrap())
        .unwrap();
    let sent = media.send(&media_packet).unwrap();
    let frame = Frame::parse(&sent).unwrap();
    assert_eq!(frame.cid, 0x62);
    assert_eq!(
        frame.payload,
        &[0x80, 0x60, 0, 7, 0, 0, 0, 0, 0, 0, 0, 42, 1, 1, 2, 3]
    );
    assert_eq!(source.suspend().unwrap(), [0x50, 9, 0x10]);
    source.acknowledge(&[0x52, 9]).unwrap();
    assert_eq!(source.close().unwrap(), [0x60, 8, 0x10]);
    source.acknowledge(&[0x62, 8]).unwrap();
    assert_eq!(source.stage(), Stage::Idle);
}

#[test]
fn ldac_media_header_wraps_sequence_and_timestamp_and_respects_mtu() {
    let mut rtp = RtpStream::new(u16::MAX, u32::MAX - 63, 8);
    assert_eq!(
        rtp.ldac_packet(&[&[1, 2, 3]], 128, 15),
        Err(MediaError::Mtu)
    );
    assert_eq!(rtp.ldac_packet(&[&[]], 128, 128), Err(MediaError::Frames));
    let first = rtp.ldac_packet(&[&[1], &[2, 3]], 128, 16).unwrap();
    assert_eq!(
        first,
        [
            0x80, 0x60, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc0, 0, 0, 0, 8, 2, 1, 2, 3
        ]
    );
    let next = rtp.ldac_packet(&[&[4]], 128, 16).unwrap();
    assert_eq!(next, [0x80, 0x60, 0, 0, 0, 0, 0, 192, 0, 0, 0, 8, 1, 4]);
}

#[test]
fn packetizes_whole_ldac_frames_using_the_negotiated_sample_clock() {
    let rate = Rate::Hz96000;
    let mode = Channels::Stereo;
    let mut encoded = Header::new(rate, mode, 22, 0).unwrap().bytes().to_vec();
    encoded.extend_from_slice(&[0; 22]);
    let mut rtp = RtpStream::new(7, 0, 5);
    assert_eq!(
        rtp.ldac_transport_packet(&encoded, Rate::Hz48000, mode, 100),
        Err(MediaError::Format)
    );
    assert_eq!(
        rtp.ldac_transport_packet(&encoded[..3], rate, mode, 100),
        Err(MediaError::InvalidFrame(ldac_core::Error::Truncated))
    );
    let batch = [encoded.as_slice(), encoded.as_slice()].concat();
    let first = rtp.ldac_transport_packet(&batch, rate, mode, 63).unwrap();
    assert_eq!(first[2..4], [0, 7]);
    assert_eq!(first[12], 2);
    assert_eq!(first[13..], batch);
    let second = rtp.ldac_transport_packet(&encoded, rate, mode, 38).unwrap();
    assert_eq!(second[2..8], [0, 8, 0, 0, 2, 0]); // Two 96 kHz frames, 256 samples per frame.
}

#[test]
fn schedules_complete_stereo_frames_at_their_sample_offsets() {
    use std::time::Duration;

    let rate = Rate::Hz48000;
    let frame = [
        Header::new(rate, Channels::Stereo, 22, 0)
            .unwrap()
            .bytes()
            .as_slice(),
        &[0; 22],
    ]
    .concat();
    let data = frame.repeat(5);
    let clip = LdacClip::new(&data).unwrap();
    assert_eq!(clip.rate(), rate);
    assert_eq!(clip.duration(), Duration::from_secs_f64(640.0 / 48_000.0));
    assert!(matches!(clip.packets(37), Err(MediaError::Mtu)));
    let mut packets = clip.packets(63).unwrap();
    for (index, frames) in [2, 2, 1].into_iter().enumerate() {
        let (offset, packet) = packets.next().unwrap().unwrap();
        let samples = index * 256;
        assert_eq!(offset, Duration::from_secs_f64(samples as f64 / 48_000.0));
        assert_eq!(
            u32::from_be_bytes(packet[4..8].try_into().unwrap()),
            samples as u32
        );
        assert_eq!(packet[12], frames);
        assert_eq!(packet[13..], frame.repeat(usize::from(frames)));
    }
    assert!(packets.next().is_none());
    drop(packets);

    assert!(matches!(
        LdacClip::new(&data[..data.len() - 1]),
        Err(MediaError::InvalidFrame(_))
    ));
    let mut mixed = data;
    mixed.extend_from_slice(
        &Header::new(Rate::Hz44100, Channels::Stereo, 22, 0)
            .unwrap()
            .bytes(),
    );
    mixed.extend_from_slice(&[0; 22]);
    assert!(matches!(LdacClip::new(&mixed), Err(MediaError::Format)));
}

#[test]
fn original_encoder_frames_survive_the_negotiated_media_path() {
    let media = configure_channel(0x41, 0x62);
    let mtu = media.remote_mtu().unwrap();
    for (quality, expected_frames) in [(Quality::Kbps660, 2), (Quality::Kbps990, 1)] {
        let mut encoder = Stereo48::new(quality);
        let pcm = [0.1; 128];
        let first = encoder.encode(&pcm, &pcm).unwrap();
        let second = encoder.encode(&pcm, &pcm).unwrap();
        let mut rtp = RtpStream::new(0, 0, 1);
        let encoded = if expected_frames == 2 {
            [first, second].concat()
        } else {
            first
        };
        let packet = rtp
            .ldac_transport_packet(&encoded, Rate::Hz48000, Channels::Stereo, mtu)
            .unwrap();
        let wire = media.send(&packet).unwrap();
        let mut link = AclLink::new(0x000b).unwrap();
        let rebuilt = receive(&mut link, &wire);
        let frame = Frame::parse(&rebuilt).unwrap();
        assert_eq!(frame.cid, 0x62);
        assert_eq!(frame.payload[12], expected_frames);
        assert_eq!(&frame.payload[13..], encoded);
    }
}

#[test]
fn negotiation_can_retry_after_peer_rejection_or_malformed_data() {
    let mut source = Source::new(2).unwrap();
    source.discover().unwrap();
    assert_eq!(source.discovered(&[2, 1, 0x04]), Err(Error::Malformed));
    assert_eq!(
        source.discovered(&[3, 1, 0x31]),
        Err(Error::Rejected(vec![0x31]))
    );
    assert_eq!(source.discover().unwrap(), [0x10, 1]);
}

#[test]
fn a_rejected_configuration_allows_the_next_endpoint_and_updates_capabilities() {
    let mut source = Source::new(1).unwrap();
    let first = source
        .set_configuration(2, &[0, 0, 0x11, 0x15, 2, 27])
        .unwrap();
    assert!(matches!(
        source.acknowledge(&[first[0] | 3, first[1], 7, 0x29]),
        Err(Error::Rejected(_))
    ));
    assert_eq!(source.stage(), Stage::Idle);
    let codec = [0, 0, 0x11, 0x15, 2, 51];
    let second = source.set_configuration(3, &codec).unwrap();
    // A peer query must not consume our pending SetConfiguration.
    let reply = source
        .answer_stream_command(&[0x70, 2, 4])
        .unwrap()
        .unwrap();
    assert_eq!(&reply[6..], &codec);
    source.acknowledge(&[second[0] | 2, second[1]]).unwrap();
    assert_eq!(source.stage(), Stage::Configured);
}
