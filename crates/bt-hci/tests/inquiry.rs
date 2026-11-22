use bt_hci::EventError;
use bt_hci::inquiry::{Inquiry, InquiryEvent, RemoteNameRequest, parse_inquiry_event};

#[test]
fn builds_general_br_edr_inquiry_and_checks_event_lengths() {
    let inquiry = Inquiry::new(8).unwrap();
    assert_eq!(inquiry.packet(), [1, 4, 5, 0x33, 0x8b, 0x9e, 8, 0]);
    assert_eq!(inquiry.duration_ms(), 10240);
    assert!(Inquiry::new(0).is_err());
    assert!(Inquiry::new(49).is_err());
    assert_eq!(
        parse_inquiry_event(&[0x0f, 4, 0, 1, 1, 4]),
        Ok(InquiryEvent::Started)
    );
    assert_eq!(
        parse_inquiry_event(&[0x0f, 4, 12, 1, 1, 4]),
        Err(EventError::Status(12))
    );
    assert_eq!(parse_inquiry_event(&[1, 1, 0]), Ok(InquiryEvent::Complete));
    assert_eq!(parse_inquiry_event(&[1, 1]), Err(EventError::Length));
}

#[test]
fn parses_multiple_classic_addresses_without_reading_beyond_result() {
    let mut event = vec![2, 29, 2];
    event.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    event.extend_from_slice(&[0; 16]);
    assert_eq!(
        parse_inquiry_event(&event),
        Ok(InquiryEvent::Results(vec![
            [1, 2, 3, 4, 5, 6],
            [7, 8, 9, 10, 11, 12]
        ]))
    );
    event[2] = 3;
    assert_eq!(parse_inquiry_event(&event), Err(EventError::Length));
}

#[test]
fn reads_the_complete_name_from_extended_inquiry_data() {
    let mut event = vec![0; 257];
    event[..9].copy_from_slice(&[0x2f, 255, 1, 1, 2, 3, 4, 5, 6]);
    event[17..29].copy_from_slice(b"\x0b\x09WH-1000XM5");
    assert_eq!(
        parse_inquiry_event(&event),
        Ok(InquiryEvent::Extended {
            address: [1, 2, 3, 4, 5, 6],
            name: Some("WH-1000XM5".into()),
        })
    );
    event[17] = 240;
    assert_eq!(parse_inquiry_event(&event), Err(EventError::Length));
}

#[test]
fn directs_a_name_request_to_one_classic_address() {
    let request = RemoteNameRequest::from_hex("112233445566").unwrap();
    assert!(RemoteNameRequest::from_hex("123").is_none());
    assert!(RemoteNameRequest::from_hex("zz2233445566").is_none());
    assert_eq!(
        request.packet(),
        [0x19, 4, 10, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 1, 0, 0, 0]
    );
    let mut event = [0; 257];
    event[..9].copy_from_slice(&[7, 255, 0, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    event[9..19].copy_from_slice(b"WH-1000XM5");
    assert_eq!(
        request.response(&event).unwrap().as_deref(),
        Some("WH-1000XM5")
    );
    event[3] = 0x77;
    assert_eq!(request.response(&event), Ok(None));
    event[3] = 0x66;
    event[2] = 4;
    assert_eq!(request.response(&event), Err(EventError::Status(4)));
}
