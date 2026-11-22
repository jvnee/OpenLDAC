use bt_hci::{Command, EventError, LocalVersion, parse_command_complete};
use bt_hci::{UsbEvent, UsbEvents, UsbIdentity, parse_usb_command_complete};

#[test]
fn barrot_padding_can_arrive_in_a_separate_interrupt_read() {
    let identity = UsbIdentity {
        vendor: 0x33fa,
        product: 0x0010,
    };
    let mut events = UsbEvents::new(identity, 16);
    let extended = [0x0e, 14, 1, 4, 0x10, 0, 0, 2, 1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        events.receive(&extended).unwrap(),
        UsbEvent::Complete {
            bytes: extended.to_vec(),
            padded: false
        }
    );
    assert_eq!(events.receive(&[0xa5]).unwrap(), UsbEvent::Padding);
    let reset = [0x0e, 4, 1, 3, 0x0c, 0];
    assert_eq!(
        events.receive(&reset).unwrap(),
        UsbEvent::Complete {
            bytes: reset.to_vec(),
            padded: false
        }
    );
    assert_eq!(events.receive(&[0xa5]).unwrap(), UsbEvent::Incomplete);
}

#[test]
fn replays_the_ugreen_barrot_live_controller_responses() {
    let identity = UsbIdentity {
        vendor: 0x33fa,
        product: 0x0010,
    };
    let mut events = UsbEvents::new(identity, 16);
    let version = [0x0e, 0x0c, 1, 1, 0x10, 0, 0x0d, 4, 2, 0x0d, 0xe7, 8, 6, 0];
    let info = parse_command_complete(&version)
        .unwrap()
        .local_version()
        .unwrap();
    assert_eq!(
        (
            info.hci_version,
            info.hci_revision,
            info.manufacturer,
            info.lmp_subversion
        ),
        (13, 516, 2279, 6)
    );

    let extended = [
        0x0e, 0x0e, 1, 4, 0x10, 0, 0, 2, 0xbf, 0xee, 0x49, 0xfa, 0xdb, 0xbf, 0x7b, 0x87,
    ];
    assert_eq!(
        events.receive(&extended).unwrap(),
        UsbEvent::Complete {
            bytes: extended.to_vec(),
            padded: false
        }
    );
    // The live probe recorded the presence of one extra byte without logging its value.
    assert_eq!(events.receive(&[0]).unwrap(), UsbEvent::Padding);
    let buffer = [0x0e, 0x0b, 1, 5, 0x10, 0, 0xa7, 2, 0xff, 9, 0, 4, 0];
    let UsbEvent::Complete {
        bytes,
        padded: false,
    } = events.receive(&buffer).unwrap()
    else {
        panic!("Expected the next event to start at its header")
    };
    let size = parse_command_complete(&bytes)
        .unwrap()
        .buffer_size()
        .unwrap();
    assert_eq!((size.acl_data_len, size.acl_packets), (679, 9));
}

#[test]
fn scopes_the_barrot_padding_workaround_to_the_extended_features_reply() {
    let hci = Command::ReadLocalExtendedFeatures(0);
    assert_eq!(hci.packet(), [4, 0x10, 1, 0]);
    let padded = [0x0e, 14, 1, 4, 0x10, 0, 0, 2, 1, 2, 3, 4, 5, 6, 7, 8, 0xa5];
    assert_eq!(parse_command_complete(&padded), Err(EventError::Length));
    for product in [0x0010, 0x0012] {
        let identity = UsbIdentity {
            vendor: 0x33fa,
            product,
        };
        assert!(identity.is_barrot());
        let (reply, ignored_padding) = parse_usb_command_complete(&padded, identity).unwrap();
        assert!(ignored_padding);
        let extended = reply.local_extended_features().unwrap();
        assert_eq!(
            (extended.page, extended.max_page, extended.features),
            (0, 2, [1, 2, 3, 4, 5, 6, 7, 8])
        );
        assert_eq!(
            parse_usb_command_complete(&[0x0e, 4, 1, 3, 0x0c, 0, 0xa5], identity),
            Err(EventError::Length)
        );
        assert!(
            !parse_usb_command_complete(&padded[..16], identity)
                .unwrap()
                .1
        );
    }
    assert_eq!(
        parse_usb_command_complete(
            &padded,
            UsbIdentity {
                vendor: 0x1234,
                product: 0x0012
            }
        ),
        Err(EventError::Length)
    );
}

#[test]
fn decodes_the_classic_controller_acl_buffer_size() {
    assert_eq!(Command::ReadBufferSize.packet(), [5, 0x10, 0]);
    let reply = [0x0e, 11, 1, 5, 0x10, 0, 0xfd, 3, 0x40, 8, 0, 4, 0];
    let size = parse_command_complete(&reply)
        .unwrap()
        .buffer_size()
        .unwrap();
    assert_eq!((size.acl_data_len, size.acl_packets), (1021, 8));
}

#[test]
fn builds_standard_usb_hci_commands_without_h4_prefix() {
    assert_eq!(Command::Reset.packet(), [0x03, 0x0c, 0]);
    assert_eq!(Command::ReadLocalVersion.packet(), [0x01, 0x10, 0]);
    assert_eq!(
        Command::ReadLocalSupportedFeatures.packet(),
        [0x03, 0x10, 0]
    );
}

#[test]
fn decodes_information_from_a_synthetic_controller() {
    let version = [
        0x0e, 12, 1, 0x01, 0x10, 0, 0x09, 0x34, 0x12, 0x09, 0x5d, 0, 0x78, 0x56,
    ];
    let complete = parse_command_complete(&version).unwrap();
    assert_eq!(complete.command_credits(), 1);
    assert_eq!(
        complete.local_version(),
        Ok(LocalVersion {
            hci_version: 9,
            hci_revision: 0x1234,
            lmp_version: 9,
            manufacturer: 0x005d,
            lmp_subversion: 0x5678,
        }),
    );

    let features = [0x0e, 12, 1, 3, 0x10, 0, 1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        parse_command_complete(&features).unwrap().local_features(),
        Ok([1, 2, 3, 4, 5, 6, 7, 8]),
    );
}

#[test]
fn rejects_truncated_unexpected_and_failed_replies() {
    let reset = [0x0e, 4, 1, 3, 0x0c, 0];
    for end in 0..reset.len() {
        assert_eq!(
            parse_command_complete(&reset[..end]),
            Err(EventError::Length)
        );
    }
    assert_eq!(
        parse_command_complete(&[0x0f, 4, 1, 3, 0x0c, 0]),
        Err(EventError::EventCode(0x0f))
    );
    assert_eq!(
        parse_command_complete(&[0x10, 1, 0x01]),
        Err(EventError::EventCode(0x10))
    );
    let reply = parse_command_complete(&reset).unwrap();
    assert_eq!(reply.reset(), Ok(()));
    assert_eq!(reply.local_version(), Err(EventError::Opcode(0x0c03)));
    let short_version = parse_command_complete(&[0x0e, 4, 1, 1, 0x10, 0]).unwrap();
    assert_eq!(short_version.local_version(), Err(EventError::Length));
    let failed = parse_command_complete(&[0x0e, 4, 1, 1, 0x10, 0x0c]).unwrap();
    assert_eq!(failed.local_version(), Err(EventError::Status(0x0c)));
}
