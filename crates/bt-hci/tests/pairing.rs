use bt_hci::inquiry::Address;
use bt_hci::pairing::{Action, LinkKey, Pairing, PairingError};

const PEER: [u8; 6] = [0x66, 0x55, 0x44, 0x33, 0x22, 0x11];

fn event(code: u8, prefix: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut event = vec![code, (prefix.len() + suffix.len()) as u8];
    event.extend_from_slice(prefix);
    event.extend_from_slice(suffix);
    event
}

fn outgoing(action: Action) -> Vec<u8> {
    let Action::Send(packet) = action else {
        panic!("expected an HCI command")
    };
    packet
}

#[test]
fn fresh_pairing_waits_for_consent_and_requires_encryption_before_returning_a_bond() {
    let mut host = Pairing::new(Address::from_hex("112233445566").unwrap(), 0x42, None).unwrap();
    assert_eq!(host.start().unwrap(), [0x11, 0x04, 2, 0x42, 0]);
    let no_key = outgoing(host.receive(&event(0x17, &PEER, &[])).unwrap());
    assert_eq!(no_key[..3], [0x0c, 0x04, 6]);
    let capabilities = outgoing(host.receive(&event(0x31, &PEER, &[])).unwrap());
    assert_eq!(capabilities[..3], [0x2b, 4, 9]);
    assert_eq!(capabilities[9..], [3, 0, 4]);
    assert!(matches!(
        host.receive(&event(0x32, &PEER, &[3, 0, 4])).unwrap(),
        Action::Ignore
    ));
    assert!(matches!(
        host.receive(&event(0x33, &PEER, &[0, 0, 0, 0])).unwrap(),
        Action::Confirm
    ));
    assert!(host.take_new_bond().is_none());
    assert_eq!(host.confirm(true).unwrap()[..3], [0x2c, 4, 6]);
    assert!(matches!(
        host.receive(&event(0x36, &[0], &PEER)).unwrap(),
        Action::Ignore
    ));
    let mut key = [0xa5; 17];
    key[16] = 7;
    host.receive(&event(0x18, &PEER, &key)).unwrap();
    assert_eq!(
        outgoing(host.receive(&[6, 3, 0, 0x42, 0]).unwrap()),
        [0x13, 4, 3, 0x42, 0, 1]
    );
    assert_eq!(
        outgoing(host.receive(&[8, 4, 0, 0x42, 0, 2]).unwrap()),
        [8, 0x14, 2, 0x42, 0]
    );
    assert!(matches!(
        host.receive(&[0x0e, 7, 1, 8, 0x14, 0, 0x42, 0, 16])
            .unwrap(),
        Action::Ready
    ));
    assert_eq!(host.take_new_bond().unwrap().as_bytes(), &[0xa5; 16]);
    assert!(host.take_new_bond().is_none());
}

#[test]
fn existing_bond_never_falls_back_to_unapproved_fresh_pairing() {
    let mut host = Pairing::new(
        Address::from_hex("112233445566").unwrap(),
        0x42,
        Some(LinkKey::new([0xa5; 16]).unwrap()),
    )
    .unwrap();
    host.start().unwrap();
    let authentication = outgoing(host.receive(&event(0x17, &PEER, &[])).unwrap());
    assert_eq!(authentication[..3], [0x0b, 4, 22]);
    assert_eq!(authentication[9..], [0xa5; 16]);
    assert_eq!(
        host.receive(&event(0x31, &PEER, &[])).err(),
        Some(PairingError::UnexpectedPairing)
    );
    assert!(host.confirm(true).is_err());
}

#[test]
fn rejects_wrong_order_and_weak_encryption() {
    let mut host = Pairing::new(
        Address::from_hex("112233445566").unwrap(),
        0x42,
        Some(LinkKey::new([0x28; 16]).unwrap()),
    )
    .unwrap();
    host.start().unwrap();
    assert!(host.take_new_bond().is_none());
    assert!(matches!(
        host.receive(&event(0x17, &[0; 6], &[])).unwrap(),
        Action::Ignore
    ));
    assert_eq!(
        host.receive(&[8, 4, 0, 0x42, 0, 1]).err(),
        Some(PairingError::State)
    );
    host.receive(&[6, 3, 0, 0x42, 0]).unwrap();
    host.receive(&[8, 4, 0, 0x42, 0, 1]).unwrap();
    assert_eq!(
        host.receive(&[0x0e, 7, 1, 8, 0x14, 0, 0x42, 0, 5]).err(),
        Some(PairingError::Encryption)
    );
}
