use ldac_core::{Channels, Error, Frame, Header, Rate};

#[test]
fn reads_and_writes_the_96khz_stereo_header() {
    let header = Header::parse(&[0xaa, 0x75, 0x18]).unwrap();
    assert_eq!(header.rate(), Rate::Hz96000);
    assert_eq!(header.channels(), Channels::Stereo);
    assert_eq!(header.payload_bytes(), 327);
    assert_eq!(header.rate().samples_per_channel(), 256);
    assert_eq!(header.frame_status(), 0);
    assert_eq!(header.bytes(), [0xaa, 0x75, 0x18]);
}

#[test]
fn finds_boundaries_in_a_concatenated_stream() {
    let mut stream = Vec::new();
    for length in [107, 217] {
        let header = Header::new(Rate::Hz48000, Channels::Stereo, length, 2).unwrap();
        stream.extend_from_slice(&header.bytes());
        stream.extend(std::iter::repeat_n(0, usize::from(length)));
    }
    let (first, remainder) = Frame::read(&stream).unwrap();
    assert_eq!(first.payload.len(), 107);
    assert_eq!(first.header.frame_status(), 2);
    let (next, tail) = Frame::read(remainder).unwrap();
    assert_eq!(next.payload.len(), 217);
    assert!(tail.is_empty());
    assert_eq!(Frame::read(&stream[..109]).err(), Some(Error::Truncated));
}

#[test]
fn rejects_invalid_headers() {
    assert_eq!(Header::parse(&[0, 0x75, 0x18]), Err(Error::Sync));
    assert_eq!(Header::parse(&[0xaa, 0xf5, 0x18]), Err(Error::Rate));
    assert_eq!(Header::parse(&[0xaa, 0x78, 0x18]), Err(Error::Channels));
    assert_eq!(
        Header::new(Rate::Hz44100, Channels::Mono, 257, 0),
        Err(Error::Length)
    );
    assert_eq!(
        Header::new(Rate::Hz88200, Channels::Stereo, 25, 4),
        Err(Error::Status)
    );
}
