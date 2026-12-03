use std::{cell::RefCell, collections::VecDeque, io, rc::Rc};

use ldac_core::{Frame, Rate, encode::Quality};
use native_profile::{Channel, ChannelMtu, L2capLink, LdacSession};

#[derive(Debug)]
enum Exchange {
    Open(Channel),
    Packet(Channel, Vec<u8>),
    Close(Channel),
}

#[test]
fn native_aptx_selects_only_advertised_formats_and_sends_the_expected_payload() {
    for hd in [false, true] {
        let codec = bt_avdtp::a2dp::FixedCodec::Aptx { hd };
        let (mut device, history) = headset((codec.frame_bytes() + if hd { 12 } else { 0 }) as u16);
        let capability = codec.capability();
        let mut response = vec![0x12, 2, 1, 0, 7, capability.len() as u8];
        response.extend_from_slice(&capability);
        device.replies = VecDeque::from([
            vec![2, 1, 8, 8],
            response,
            vec![0x22, 3],
            vec![0x32, 6],
            vec![0x42, 7],
            vec![0x52, 8],
        ]);
        let mut session = native_profile::AudioSession::prepare_aptx(device, hd).unwrap();
        assert_eq!(session.fixed_config(), Some(codec));
        session.start().unwrap();
        assert_eq!(
            session.send_pcm(&[[0.0; 2]; 128]).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        let frame = vec![0x55; codec.frame_bytes()];
        session.send_encoded(&frame).unwrap();
        session.send_encoded(&frame).unwrap();
        session.close().unwrap();
        let events = history.borrow();
        let media: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Exchange::Packet(Channel::Media, bytes) => Some(bytes),
                _ => None,
            })
            .collect();
        assert_eq!(media.len(), 2);
        if hd {
            assert_eq!(&media[0][12..], &frame);
            assert_eq!(u32::from_be_bytes(media[1][4..8].try_into().unwrap()), 128);
        } else {
            assert_eq!(media[0], &frame);
        }
        let (device, _) = headset(440); // LDAC-only receiver.
        assert_eq!(
            native_profile::AudioSession::prepare_aptx(device, hd)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::Unsupported
        );
    }
}

#[test]
fn native_aac_negotiates_lc_and_fragments_a_complete_latm_element() {
    let (mut device, history) = headset(100);
    device.replies = VecDeque::from([
        vec![2, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 8, 0, 2, 0xc0, 1, 0x8c, 0x84, 0xe2, 0],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let mut session = native_profile::AudioSession::prepare_aac(device).unwrap();
    assert_eq!(session.media_mtu(), 100);
    assert_eq!(session.sent_media_packets(), 0);
    assert_eq!(session.aac_config().unwrap().bitrate(), 320_000);
    assert_eq!(session.frames_per_packet(Quality::Kbps990), 1);
    session.start().unwrap();
    session.send_encoded(&[1; 700]).unwrap();
    session.send_encoded(&[2; 20]).unwrap();
    let sent = session.sent_media_packets();
    session.close().unwrap();
    let events = history.borrow();
    let packets: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Exchange::Packet(Channel::Media, p) => Some(p),
            _ => None,
        })
        .collect();
    assert!(packets.len() > 2);
    assert_eq!(sent, packets.len() as u64);
    assert!(packets.iter().all(|p| p.len() <= 100));
    assert_eq!(packets.last().unwrap()[1] & 0x80, 0x80);
    assert_eq!(
        u32::from_be_bytes(packets.last().unwrap()[4..8].try_into().unwrap()),
        1024
    );
}

#[test]
fn complete_aac_policy_rejects_oversized_frames_without_sending_fragments() {
    let (mut device, history) = headset(440);
    device.replies = VecDeque::from([
        vec![2, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 8, 0, 2, 0xc0, 1, 0x8c, 0x84, 0xe2, 0],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let mut session = native_profile::AudioSession::prepare_aac(device).unwrap();
    session.require_complete_aac_frames();
    session.start().unwrap();
    assert_eq!(
        session.send_encoded(&[1; 700]).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(session.sent_media_packets(), 0);
    session.send_encoded(&[1; 420]).unwrap();
    session.close().unwrap();
    let events = history.borrow();
    let media: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].len(), 440);
    assert_eq!(media[0][1] & 0x80, 0x80);
    assert_eq!(&media[0][2..8], &[0; 6]);
}

#[test]
fn native_xq_requires_dual_channel_and_retains_the_safe_default() {
    use bt_avdtp::a2dp::SbcOptions;
    let (mut device, _) = headset(672);
    device.replies = VecDeque::from([
        vec![2, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 6, 0, 0, 0x15, 0x15, 2, 53],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let mut session = native_profile::AudioSession::prepare_sbc_xq(
        device,
        SbcOptions {
            bitpool: 27,
            ..Default::default()
        },
    )
    .unwrap();
    let config = session.sbc_config().unwrap();
    assert_eq!(config.name(), "SBC-XQ");
    assert_eq!(config.capability()[2], 0x14);
    assert_eq!(config.bitpool(), 27);
    let high = session.sbc_for_quality(Quality::Kbps990).unwrap();
    assert_eq!(high.bitpool(), 38);
    session.start().unwrap();
    let mut frame = vec![0; high.frame_bytes()];
    frame[0] = 0x9c;
    frame[2] = high.bitpool();
    session
        .send_at_quality(&frame, Some(Quality::Kbps990))
        .unwrap();
    session.close().unwrap();
}

#[test]
fn native_sbc_negotiates_the_advertised_shape_and_sends_continuous_rtp() {
    use bt_avdtp::a2dp::{Allocation, SbcOptions};
    let (mut device, history) = headset(672);
    device.replies = VecDeque::from([
        vec![0x02, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 6, 0, 0, 0x11, 0x15, 2, 53],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let options = SbcOptions {
        blocks: 16,
        subbands: 8,
        allocation: Allocation::Loudness,
        bitpool: 35,
        override_maximum: false,
    };
    let mut session = native_profile::AudioSession::prepare_sbc(device, options).unwrap();
    let config = session.sbc_config().unwrap();
    assert_eq!(config.bitpool(), 35);
    session.start().unwrap();
    for _ in 0..2 {
        let mut frame = vec![0; config.frame_bytes()];
        frame[0] = 0x9c;
        frame[2] = config.bitpool();
        session.send_encoded(&frame).unwrap();
    }
    assert!(session.send_encoded(&[0; 3]).is_err());
    session.close().unwrap();
    let events = history.borrow();
    let packets: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(packets.len(), 2);
    assert_eq!(packets[0][12], 1);
    assert_eq!(u16::from_be_bytes(packets[1][2..4].try_into().unwrap()), 1);
    assert_eq!(
        u32::from_be_bytes(packets[1][4..8].try_into().unwrap()),
        128
    );
    assert!(events.iter().any(|event| matches!(event, Exchange::Packet(Channel::Signalling,bytes) if bytes[1] == 3 && bytes.ends_with(&config.capability()))));
}

#[test]
fn native_override_agrees_to_53_before_sending_frames_above_advertised_27() {
    use bt_avdtp::a2dp::SbcOptions;
    let (mut device, history) = headset(895);
    device.replies = VecDeque::from([
        vec![2, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 6, 0, 0, 0x3f, 0xff, 2, 27],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let mut session = native_profile::AudioSession::prepare_sbc(
        device,
        SbcOptions {
            bitpool: 53,
            override_maximum: true,
            ..Default::default()
        },
    )
    .unwrap();
    let settings = native_profile::playback::Settings {
        codec: 1,
        bitpool: 53,
        sbc_override: true,
        ..Default::default()
    };
    assert!(!session.sbc_needs_range_change(settings));
    assert!(
        session.sbc_needs_range_change(native_profile::playback::Settings {
            bitpool: 61,
            ..settings
        })
    );
    assert!(
        !session.sbc_needs_range_change(native_profile::playback::Settings {
            bitpool: 61,
            sbc_override: false,
            ..settings
        })
    );
    session.start().unwrap();
    let config = session.sbc_config().unwrap();
    let mut frame = vec![0; config.frame_bytes()];
    frame[0] = 0x9c;
    frame[2] = 53;
    session.send_encoded(&frame).unwrap();
    session.close().unwrap();
    assert!(history.borrow().iter().any(|entry|matches!(entry,Exchange::Packet(Channel::Signalling,packet) if packet[1]==3 && packet.ends_with(&[0,0,0x11,0x15,2,53]))));
}

#[test]
fn native_sbc_fits_every_quality_to_a_small_media_channel() {
    use bt_avdtp::a2dp::SbcOptions;
    let (mut device, history) = headset(80);
    device.replies = VecDeque::from([
        vec![2, 1, 8, 8],
        vec![0x12, 2, 1, 0, 7, 6, 0, 0, 0x11, 0x15, 2, 53],
        vec![0x22, 3],
        vec![0x32, 6],
        vec![0x42, 7],
        vec![0x52, 8],
    ]);
    let mut session = native_profile::AudioSession::prepare_sbc(
        device,
        SbcOptions {
            bitpool: 27,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(session.maximum_quality(), Quality::Kbps990);
    session.start().unwrap();
    for quality in [Quality::Kbps990, Quality::Kbps660, Quality::Kbps330] {
        let config = session.sbc_for_quality(quality).unwrap();
        let mut bytes = vec![0; config.frame_bytes()];
        bytes[0] = 0x9c;
        bytes[2] = config.bitpool();
        session.send_at_quality(&bytes, Some(quality)).unwrap();
    }
    session.close().unwrap();
    assert!(
        history
            .borrow()
            .iter()
            .all(|event| !matches!(event,Exchange::Packet(Channel::Media,bytes) if bytes.len()>80))
    );
}

#[test]
fn quality_changes_preserve_rtp_sequence_time_and_media_limits() {
    let (device, history) = headset(672);
    let mut session = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps330).unwrap();
    assert_eq!(session.maximum_quality(), Quality::Kbps990);
    let mut encoder = ldac_core::encode::Stereo::new(Rate::Hz48000, Quality::Kbps990);
    for quality in [
        Quality::Kbps990,
        Quality::Kbps660,
        Quality::Kbps330,
        Quality::Kbps990,
    ] {
        encoder.set_quality(quality);
        let frame = encoder.encode(&[0.1; 128], &[0.1; 128]).unwrap();
        session.send_encoded(&frame).unwrap();
    }
    session.close().unwrap();
    let operations = history.borrow();
    let packets: Vec<_> = operations
        .iter()
        .filter_map(|event| match event {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    for (index, packet) in packets.iter().enumerate() {
        assert_eq!(
            u16::from_be_bytes(packet[2..4].try_into().unwrap()) as usize,
            index
        );
        assert_eq!(
            u32::from_be_bytes(packet[4..8].try_into().unwrap()) as usize,
            index * 128
        );
        assert_eq!(packet.len(), [343, 233, 123, 343][index]);
    }
    for (mtu, maximum) in [(128, Quality::Kbps330), (240, Quality::Kbps660)] {
        let (device, _) = headset(mtu);
        let session = LdacSession::prepare(device, Rate::Hz48000, Quality::Kbps330).unwrap();
        assert_eq!(session.maximum_quality(), maximum);
    }
}

#[test]
fn a_headset_without_ldac_is_rejected_before_opening_media() {
    let (mut device, history) = headset(895);
    // A standards-compliant SBC sink from any brand is not an LDAC sink.
    device.replies = VecDeque::from([
        vec![0x02, 1, 0x08, 8],
        vec![0x12, 2, 1, 0, 7, 6, 0, 0, 0x21, 0x15, 2, 53],
    ]);
    let error = LdacSession::prepare(device, Rate::Hz48000, Quality::Kbps990)
        .err()
        .expect("SBC-only headphones must not be configured as LDAC");
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    let operations = history.borrow();
    assert!(
        !operations
            .iter()
            .any(|event| matches!(event, Exchange::Open(Channel::Media)))
    );
    assert!(matches!(
        operations.last(),
        Some(Exchange::Close(Channel::Signalling))
    ));
}

#[test]
fn answers_the_headsets_discover_before_waiting_for_our_discover_reply() {
    let (mut device, history) = headset(672);
    // The XM5 opens signalling and asks Discover before replying to ours.
    device.replies[0] = vec![0x10, 1];
    let session = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps990).unwrap();
    let operations = history.borrow();
    assert!(operations.iter().any(|operation| matches!(operation,
        Exchange::Packet(Channel::Signalling, packet) if packet == &[0x12, 1, 4, 0])));
    drop(operations);
    session.close().unwrap();
}

#[test]
fn separately_encoded_audio_is_validated_before_sending() {
    let (device, history) = headset(672);
    let mut session = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps990).unwrap();
    assert!(session.send_encoded(&[0; 330]).is_err());
    let mut encoder = ldac_core::encode::Stereo::new(Rate::Hz48000, Quality::Kbps990);
    let packet = encoder.encode(&[0.1; 128], &[0.1; 128]).unwrap();
    session.send_encoded(&packet).unwrap();
    session.close().unwrap();
    let operations = history.borrow();
    let media: Vec<_> = operations
        .iter()
        .filter_map(|item| match item {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(media.len(), 1);
    assert_eq!(&media[0][13..], packet);
}

#[test]
fn a_larger_media_mtu_batches_two_high_quality_frames_with_continuous_timestamps() {
    let (device, history) = headset(895);
    let mut session = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps990).unwrap();
    assert_eq!(session.frames_per_packet(Quality::Kbps990), 2);
    let mut encoder = ldac_core::encode::Stereo::new(Rate::Hz48000, Quality::Kbps990);
    let first = encoder.encode(&[0.1; 128], &[0.1; 128]).unwrap();
    let second = encoder.encode(&[0.1; 128], &[0.1; 128]).unwrap();
    session.send_encoded(&[first, second].concat()).unwrap();
    session.send_pcm(&[[0.0; 2]; 128]).unwrap();
    session.close().unwrap();
    let operations = history.borrow();
    let media: Vec<_> = operations
        .iter()
        .filter_map(|item| match item {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(media[0].len(), 673);
    assert_eq!(media[0][12], 2);
    assert_eq!(&media[1][2..8], &[0, 1, 0, 0, 1, 0]);
}

struct Headset {
    history: Rc<RefCell<Vec<Exchange>>>,
    replies: VecDeque<Vec<u8>>,
    control: VecDeque<Vec<u8>>,
    media_mtu: u16,
}

impl L2capLink for Headset {
    fn open(&mut self, channel: Channel) -> io::Result<ChannelMtu> {
        self.history.borrow_mut().push(Exchange::Open(channel));
        Ok(ChannelMtu {
            send: if channel == Channel::Media {
                self.media_mtu
            } else {
                672
            },
            receive: 672,
        })
    }

    fn send(&mut self, channel: Channel, packet: &[u8]) -> io::Result<()> {
        self.history
            .borrow_mut()
            .push(Exchange::Packet(channel, packet.to_vec()));
        Ok(())
    }

    fn receive(&mut self, channel: Channel, packet: &mut [u8]) -> io::Result<usize> {
        assert_eq!(channel, Channel::Signalling);
        let reply = self.replies.pop_front().expect("unexpected request");
        packet[..reply.len()].copy_from_slice(&reply);
        Ok(reply.len())
    }

    fn poll_signalling(&mut self, packet: &mut [u8]) -> io::Result<Option<usize>> {
        Ok(self.control.pop_front().map(|reply| {
            packet[..reply.len()].copy_from_slice(&reply);
            reply.len()
        }))
    }

    fn close(&mut self, channel: Channel) -> io::Result<()> {
        self.history.borrow_mut().push(Exchange::Close(channel));
        Ok(())
    }
}

fn headset(media_mtu: u16) -> (Headset, Rc<RefCell<Vec<Exchange>>>) {
    let history = Rc::new(RefCell::new(Vec::new()));
    let h = Headset {
        history: history.clone(),
        replies: VecDeque::from([
            vec![0x90, 1],
            vec![0x02, 1, 0x08, 8, 0x0c, 8],
            vec![0x13, 2, 0x12],
            vec![
                0x22, 2, 1, 0, 7, 10, 0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x10, 1,
            ],
            vec![0x32, 3],
            vec![0x42, 6],
            vec![0x52, 7],
            vec![0x62, 8],
        ]),
        media_mtu,
        control: VecDeque::new(),
    };
    (h, history)
}

#[test]
fn ldac_negotiates_over_signalling_and_only_sends_audio_on_media() {
    let (device, history) = headset(672);
    let mut session = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps990).unwrap();
    session.send_pcm(&[[0.0; 2]; 128]).unwrap();
    session.send_pcm(&[[0.0; 2]; 128]).unwrap();
    session.close().unwrap();

    let operations = history.borrow();
    assert!(matches!(operations[0], Exchange::Open(Channel::Signalling)));
    assert!(
        operations
            .iter()
            .any(|operation| matches!(operation, Exchange::Open(Channel::Media)))
    );
    assert!(matches!(
        operations.last(),
        Some(Exchange::Close(Channel::Signalling))
    ));
    let [first, second] = operations
        .iter()
        .filter_map(|operation| match operation {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("expected two LDAC media packets")
    };
    assert_eq!(&first[2..8], &[0, 0, 0, 0, 0, 0]);
    assert_eq!(&second[2..8], &[0, 1, 0, 0, 0, 128]);
    assert_eq!(first[12], 1);
    let (frame, rest) = Frame::read(&first[13..]).unwrap();
    assert_eq!(frame.header.rate(), Rate::Hz48000);
    assert_eq!(frame.header.payload_bytes() + 3, 330);
    assert!(rest.is_empty());
}

#[test]
fn an_insufficient_media_mtu_never_starts_playback_and_releases_channels() {
    let (device, history) = headset(300);
    let Err(error) = LdacSession::connect(device, Rate::Hz48000, Quality::Kbps990) else {
        panic!("expected MTU to fail")
    };
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    let operations = history.borrow();
    assert!(matches!(
        operations.last(),
        Some(Exchange::Close(Channel::Signalling))
    ));
    assert!(!operations.iter().any(|operation| {
        matches!(operation, Exchange::Packet(Channel::Media, _))
            || matches!(operation, Exchange::Packet(Channel::Signalling, packet) if packet[1] == 7)
    }));
}

#[test]
fn negotiates_96_khz_and_advances_by_a_native_256_sample_hop() {
    let (mut device, history) = headset(672);
    device.replies[3][14] = 0x14;
    let mut session = LdacSession::connect(device, Rate::Hz96000, Quality::Kbps990).unwrap();
    assert!(session.send_pcm(&[[0.0; 2]; 128]).is_err());
    session.send_pcm(&[[0.0; 2]; 256]).unwrap();
    session.send_pcm(&[[0.0; 2]; 256]).unwrap();
    session.close().unwrap();

    let operations = history.borrow();
    assert!(operations.iter().any(|operation| matches!(operation,
        Exchange::Packet(Channel::Signalling, bytes) if bytes[1] == 3 && bytes[16] == 0x04)));
    let packet = operations
        .iter()
        .rev()
        .find_map(|operation| match operation {
            Exchange::Packet(Channel::Media, bytes) => Some(bytes),
            _ => None,
        })
        .unwrap();
    assert_eq!(&packet[2..8], &[0, 1, 0, 0, 1, 0]);
    assert_eq!(
        Frame::read(&packet[13..]).unwrap().0.header.rate(),
        Rate::Hz96000
    );
}

#[test]
fn opens_without_playing_and_resumes_after_suspend() {
    let (mut device, history) = headset(672);
    device.replies.pop_back();
    device
        .replies
        .extend([vec![0x62, 9], vec![0x72, 7], vec![0x82, 8]]);
    let mut session = LdacSession::prepare(device, Rate::Hz48000, Quality::Kbps660).unwrap();
    let samples = [[0.0; 2]; 128];
    assert_eq!(
        session.send_pcm(&samples).unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    session.start().unwrap();
    session.send_pcm(&samples).unwrap();
    session.suspend().unwrap();
    assert_eq!(
        session.send_pcm(&samples).unwrap_err().kind(),
        io::ErrorKind::NotConnected
    );
    session.start().unwrap();
    session.send_pcm(&samples).unwrap();
    session.close().unwrap();
    let operations = history.borrow();
    let signals = operations
        .iter()
        .filter_map(|operation| match operation {
            Exchange::Packet(Channel::Signalling, packet) => Some(packet[1]),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(&signals[6..], &[7, 9, 7, 8]);
}

#[test]
fn accepts_peer_start_and_suspend_only_for_the_configured_endpoint() {
    let (mut device, history) = headset(672);
    device.control.extend([
        vec![0xa0, 7, 8],
        vec![0xb0, 7, 4],
        vec![0xc0, 7, 4],
        vec![0xd0, 9, 4],
    ]);
    device.replies.pop_back();
    device.replies.pop_back();
    device.replies.push_back(vec![0x52, 8]);
    let mut session = LdacSession::prepare(device, Rate::Hz48000, Quality::Kbps660).unwrap();
    session.poll_control().unwrap();
    assert!(!session.is_streaming());
    session.poll_control().unwrap();
    assert!(session.is_streaming());
    session.poll_control().unwrap();
    assert!(session.is_streaming());
    session.poll_control().unwrap();
    assert!(!session.is_streaming());
    session.close().unwrap();
    let operations = history.borrow();
    let responses = operations
        .iter()
        .filter_map(|operation| match operation {
            Exchange::Packet(Channel::Signalling, bytes) if bytes[0] & 0x0f != 0 => {
                Some(bytes.as_slice())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        responses,
        [
            &[0x92, 1, 4, 0][..],
            &[0xa3, 7, 8, 0x12][..],
            &[0xb2, 7],
            &[0xc3, 7, 4, 0x31],
            &[0xd2, 9],
        ]
    );
}
#[test]
fn sony_ldac_backend_roundtrips_per_device_and_reconnects() {
    use native_profile::playback::{Command, Control, Request, Settings};
    let settings = Settings {
        codec: 6,
        rate: 4,
        depth: 3,
        ..Settings::default()
    };
    assert_eq!(Settings::decode(settings.encode()), Some(settings));
    assert_eq!(settings.encode().to_le_bytes()[0], 7);
    let control = Control::default();
    control.bind(7, Settings::default);
    let generation = control.generation();
    let reply = control.handle(
        Request {
            key: 7,
            command: Command::Set(settings),
        },
        |key, saved| {
            assert_eq!(key, 7);
            assert_eq!(saved, settings);
            Ok(())
        },
    );
    assert_eq!(reply[5], 0);
    assert_eq!(reply[15], 6);
    assert!(control.generation() > generation);
}

#[test]
fn sony_backend_requires_v6_request_without_changing_old_codec_contracts() {
    use native_profile::playback::Request;
    let mut request = [0_u8; 24];
    request[..4].copy_from_slice(b"OLDC");
    request[4] = 6;
    request[5] = 1;
    request[8] = 1;
    request[12] = 6;
    request[16..24].copy_from_slice(&7_u64.to_le_bytes());
    assert!(Request::decode(&request).is_some());
    request[4] = 5;
    assert!(Request::decode(&request).is_none());
    request[12] = 5;
    assert!(Request::decode(&request).is_some());
    request[4] = 4;
    assert!(Request::decode(&request).is_none());
}
#[test]
fn native_lhdc_is_explicit_negotiated_and_rejects_undersized_media() {
    for mtu in [313, 314, 440, 895] {
        let (mut device, history) = headset(mtu);
        let capability = bt_avdtp::lhdc::LhdcV5Config::local_capability();
        let mut caps = vec![0x12, 2, 1, 0, 7, capability.len() as u8];
        caps.extend_from_slice(&capability);
        device.replies = VecDeque::from([
            vec![2, 1, 8, 8],
            caps,
            vec![0x22, 3],
            vec![0x32, 6],
            vec![0x42, 7],
            vec![0x52, 8],
        ]);
        let prepared = native_profile::AudioSession::prepare_lhdcv5(device);
        if mtu < 314 {
            assert!(prepared.is_err());
            continue;
        }
        let mut session = prepared.unwrap();
        assert_eq!(session.lhdc_config().unwrap().bits(), 24);
        session.start().unwrap();
        let mut encoded = vec![0; 252];
        encoded[0] = 125;
        session.send_encoded(&encoded).unwrap();
        session.send_encoded(&encoded).unwrap();
        assert!(session.send_encoded(&encoded[..251]).is_err());
        session.close().unwrap();
        let events = history.borrow();
        let media: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Exchange::Packet(Channel::Media, bytes) => Some(bytes),
                _ => None,
            })
            .collect();
        assert_eq!(media.len(), 2);
        assert_eq!(&media[0][12..14], &[4, 0]);
        assert_eq!(&media[1][12..14], &[4, 1]);
        assert_eq!(u32::from_be_bytes(media[1][4..8].try_into().unwrap()), 240);
    }
    let (device, history) = headset(895); // LDAC-only simulated receiver, like the current XM5 capability.
    assert!(native_profile::AudioSession::prepare_lhdcv5(device).is_err());
    assert!(
        !history
            .borrow()
            .iter()
            .any(|e| matches!(e, Exchange::Open(Channel::Media)))
    );
}
