use bt_hci::acl::{AclCredits, AclLink, Error, UsbAclPackets, fragment};

#[test]
fn acl_fragments_use_the_correct_handle_boundary_and_length_fields() {
    let frame = [3, 0, 0x40, 0, 0xaa, 0xbb, 0xcc];
    let mut packets = fragment(0x0123, &frame, 5).unwrap();
    assert_eq!(packets[0], [0x23, 1, 5, 0, 3, 0, 0x40, 0, 0xaa]);
    assert_eq!(packets[1], [0x23, 0x11, 2, 0, 0xbb, 0xcc]);
    packets[0][1] |= 0x20; // A controller can mark the first incoming packet flushable.
    let mut acl = AclLink::new(0x0123).unwrap();
    assert_eq!(acl.receive(&packets[1]), Err(Error::UnexpectedContinuation));
    assert_eq!(acl.receive(&packets[0]), Ok(None));
    assert_eq!(acl.receive(&[0x24, 0x11, 2, 0, 0, 0]), Err(Error::Handle));
    assert_eq!(acl.receive(&packets[1]), Ok(Some(frame.to_vec())));
}

#[test]
fn acl_reassembly_can_recover_after_a_lost_fragment() {
    let frame = [3, 0, 0x40, 0, 0xaa, 0xbb, 0xcc];
    let packets = fragment(0x0123, &frame, 5).unwrap();
    let mut acl = AclLink::new(0x0123).unwrap();
    assert_eq!(acl.receive(&packets[0]), Ok(None));
    assert_eq!(
        acl.receive(&[0x23, 0x11, 3, 0, 1, 2, 3]),
        Err(Error::Length)
    );
    assert_eq!(acl.receive(&packets[1]), Err(Error::UnexpectedContinuation));
    assert_eq!(acl.receive(&packets[0]), Ok(None));
    let whole = fragment(0x0123, &frame, 7).unwrap();
    assert_eq!(acl.receive(&whole[0]), Ok(Some(frame.to_vec())));
}

#[test]
fn reads_a_bulk_packet_larger_than_one_usb_read() {
    let wire = [0x42, 0x20, 7, 0, 3, 0, 0x40, 0, 1, 2, 3];
    let mut usb = UsbAclPackets::new();
    assert_eq!(usb.receive(&wire[..2]).unwrap(), None);
    assert_eq!(usb.receive(&wire[2..8]).unwrap(), None);
    assert_eq!(usb.receive(&wire[8..]).unwrap(), Some(wire.to_vec()));
    assert_eq!(usb.receive(&wire).unwrap(), Some(wire.to_vec()));
}

#[test]
fn host_acl_credits_replenish_only_for_the_active_link() {
    let mut credits = AclCredits::new(0x42, 2).unwrap();
    credits.sent().unwrap();
    credits.sent().unwrap();
    assert_eq!(credits.sent(), Err(Error::Credits));
    assert_eq!(
        credits.on_event(&[0x13, 9, 2, 0x43, 0, 8, 0, 0x42, 0, 1, 0]),
        Ok(())
    );
    assert_eq!(credits.available(), 1);
    assert_eq!(
        credits.on_event(&[0x13, 5, 1, 0x42, 0, 2, 0]),
        Err(Error::Credits)
    );
    assert_eq!(credits.available(), 1);
    credits.sent().unwrap();
    credits.on_event(&[0x13, 5, 1, 0x42, 0, 2, 0]).unwrap();
    assert_eq!(credits.available(), 2);
}
