use bt_l2cap::{AVDTP_PSM, Channel, Error, Frame, encode_frame};

fn signal(payload: &[u8]) -> Vec<u8> {
    encode_frame(1, payload).unwrap()
}

#[test]
fn connection_waits_for_pending_response_and_enforces_both_mtus() {
    let mut channel = Channel::new(AVDTP_PSM, 0x0040, 80, 1).unwrap();
    channel.connect().unwrap();
    assert_eq!(
        channel.on_signalling(&signal(&[3, 1, 8, 0, 0, 0, 0x40, 0, 1, 0, 2, 0])),
        Ok(vec![])
    );
    assert_eq!(channel.send(&[]), Err(Error::State));

    let success = signal(&[3, 1, 8, 0, 0x61, 0, 0x40, 0, 0, 0, 0, 0]);
    let mut combined = success[4..].to_vec();
    combined.push(4);
    assert_eq!(
        channel.on_signalling(&signal(&combined)),
        Err(Error::Length)
    );
    assert_eq!(channel.on_signalling(&success).unwrap().len(), 1);

    // The peer agrees to receive 52 bytes and the local side limits its own input to 70.
    channel
        .on_signalling(&signal(&[5, 2, 10, 0, 0x40, 0, 0, 0, 0, 0, 1, 2, 70, 0]))
        .unwrap();
    assert!(!channel.is_open());
    channel
        .on_signalling(&signal(&[4, 10, 8, 0, 0x40, 0, 0, 0, 1, 2, 52, 0]))
        .unwrap();
    assert_eq!(channel.remote_mtu(), Some(52));
    assert_eq!(channel.send(&[0; 53]), Err(Error::Mtu));
    assert_eq!(
        channel.receive(&encode_frame(0x40, &[0; 71]).unwrap()),
        Err(Error::Mtu)
    );
    let disconnect = channel.disconnect().unwrap();
    assert_eq!(
        Frame::parse(&disconnect).unwrap().payload,
        &[6, 3, 4, 0, 0x61, 0, 0x40, 0]
    );
    channel
        .on_signalling(&signal(&[7, 3, 4, 0, 0x61, 0, 0x40, 0]))
        .unwrap();
    assert!(!channel.is_open());
    assert!(channel.connect().is_ok());
}
