use bt_hci::EventError;
use bt_hci::inquiry::Address;
use bt_hci::link::{CreateConnection, Disconnect};

#[test]
fn opens_and_closes_an_acl_link_to_one_headset() {
    let address = Address::from_hex("112233445566").unwrap();
    let connect = CreateConnection(address);
    assert_eq!(
        connect.packet(),
        [
            5, 4, 13, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 6, 0x33, 1, 0, 0, 0, 1
        ]
    );
    assert_eq!(connect.response(&[15, 4, 0, 1, 5, 4]), Ok(None));
    let result = [3, 11, 0, 0x42, 0, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 1, 0];
    assert_eq!(connect.response(&result), Ok(Some(0x42)));

    let close = Disconnect(0x42);
    assert_eq!(close.packet(), [6, 4, 3, 0x42, 0, 0x13]);
    assert_eq!(close.response(&[5, 4, 0, 0x43, 0, 0x16]), Ok(false));
    assert_eq!(close.response(&[5, 4, 0, 0x42, 0, 0x16]), Ok(true));
    assert_eq!(
        connect.response(&[15, 4, 0x0c, 1, 5, 4]),
        Err(EventError::Status(0x0c))
    );
}

#[test]
fn media_connection_allows_multi_slot_basic_rate_and_edr_packets() {
    let connect = CreateConnection(Address::from_hex("112233445566").unwrap());
    let mut expected = connect.packet();
    expected[9..11].copy_from_slice(&0xcc18_u16.to_le_bytes());
    assert_eq!(connect.media_packet(), expected);
}
