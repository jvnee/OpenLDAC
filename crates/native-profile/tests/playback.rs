use std::{cell::RefCell, collections::VecDeque, io, rc::Rc};

use ldac_core::{Frame, Rate, encode::Quality};
use native_profile::{Channel, ChannelMtu, L2capLink, LdacSession};

#[derive(Debug)]
enum Exchange {
    Open(Channel),
    Packet(Channel, Vec<u8>),
    Close(Channel),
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
    assert!(matches!(operations[6], Exchange::Open(Channel::Media)));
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
    assert_eq!(&signals[5..], &[7, 9, 7, 8]);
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
            &[0xa3, 7, 8, 0x12][..],
            &[0xb2, 7],
            &[0xc3, 7, 4, 0x31],
            &[0xd2, 9],
        ]
    );
}
