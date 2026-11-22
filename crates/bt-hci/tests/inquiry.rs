use bt_hci::EventError;
use bt_hci::inquiry::{Inquiry, InquiryEvent, parse_inquiry_event};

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
