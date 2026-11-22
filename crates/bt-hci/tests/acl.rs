use bt_hci::acl::{AclLink, Error, fragment};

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
