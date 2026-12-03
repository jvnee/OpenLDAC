#[path = "../examples/support/avdtp_session.rs"]
mod avdtp_session;

use avdtp_session::{Signalling, Wire};
use bt_avdtp::{Source, Stage};
use bt_l2cap::{Channel, Frame, encode_frame};
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Default)]
struct Peer {
    incoming: VecDeque<Vec<u8>>,
    sent: Vec<Vec<u8>>,
    reject_open: bool,
    reject_close: bool,
    fail_abort: bool,
    mtu: u16,
    active_sink: u8,
    open_rejects: Vec<u8>,
    config_rejects: Vec<u8>,
    media_mtus: VecDeque<u16>,
    fail_disconnect: bool,
    malformed_close: bool,
}
impl Peer {
    fn signal(&mut self, code: u8, id: u8, words: &[u16], tail: &[u8]) {
        let mut p = vec![code, id];
        p.extend_from_slice(&((words.len() * 2 + tail.len()) as u16).to_le_bytes());
        for w in words {
            p.extend_from_slice(&w.to_le_bytes());
        }
        p.extend_from_slice(tail);
        self.incoming.push_back(encode_frame(1, &p).unwrap());
    }
    fn control(&mut self, p: &[u8]) {
        self.incoming.push_back(encode_frame(0x40, p).unwrap());
    }
    fn requests(&self) -> Vec<u8> {
        self.sent
            .iter()
            .filter_map(|p| {
                let f = Frame::parse(p).unwrap();
                (f.cid == 0x80 && f.payload[0] & 3 == 0).then(|| f.payload[1])
            })
            .collect()
    }
}
impl Wire for Peer {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.sent.push(bytes.to_vec());
        let f = Frame::parse(bytes).unwrap();
        let p = f.payload;
        if f.cid == 1 {
            let word = |at| u16::from_le_bytes([p[at], p[at + 1]]);
            match p[0] {
                2 => {
                    let local = word(6);
                    self.signal(3, p[1], &[local + 0x40, local, 0, 0], &[]);
                }
                4 => {
                    let local = word(4) - 0x40;
                    let mtu = if local == 0x41 {
                        self.media_mtus.pop_front().unwrap_or(self.mtu)
                    } else {
                        672
                    };
                    self.control(&[0xe0, 2, 4]); // must be answered while opening channels
                    self.signal(4, 100, &[local, 0], &[1, 2, mtu as u8, (mtu >> 8) as u8]);
                    self.signal(5, p[1], &[local, 0, 0], &[]);
                }
                6 => {
                    if self.fail_disconnect {
                        return Err("scripted disconnect failure".into());
                    }
                    self.control(&[0xd0, 1]);
                    self.signal(7, p[1], &[word(4), word(6)], &[]);
                }
                _ => (),
            }
        } else if f.cid == 0x80 && p[0] & 3 == 0 {
            if p[1] == 3 {
                self.active_sink = p[2] >> 2;
            }
            if p[1] == 10 && self.fail_abort {
                return Err("scripted transport failure".into());
            }
            self.control(&[0xf0, 12, 4]); // same incoming router during exchanges
            let reject = (p[1] == 6
                && (self.reject_open || self.open_rejects.contains(&self.active_sink)))
                || (p[1] == 8 && self.reject_close)
                || (p[1] == 3 && self.config_rejects.contains(&self.active_sink));
            let mut response = vec![p[0] | if reject { 3 } else { 2 }, p[1]];
            if reject || (p[1] == 8 && self.malformed_close) {
                response.push(0x31);
            }
            self.control(&response);
        }
        Ok(())
    }
    fn receive(&mut self, _: Instant) -> Result<Vec<u8>, String> {
        self.incoming.pop_front().ok_or("scripted timeout".into())
    }
}
fn setup(peer: &mut Peer) -> (Source, Channel) {
    let channel = Signalling(peer).open_channel(0x40, 1, None).unwrap();
    (Source::new(1).unwrap(), channel)
}
fn attempt(
    peer: &mut Peer,
    source: &mut Source,
    channel: &mut Channel,
    valid: bool,
) -> Result<bool, String> {
    let configure = source
        .set_configuration(2, &[0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x10, 1])
        .unwrap();
    Signalling(peer)
        .prepare(source, channel, &configure, |_| valid.then_some(()))
        .map(|r| r.is_some())
}
#[test]
fn open_rejection_aborts_then_allows_another_candidate() {
    let mut peer = Peer {
        reject_open: true,
        mtu: 672,
        ..Peer::default()
    };
    let (mut source, mut channel) = setup(&mut peer);
    assert!(!attempt(&mut peer, &mut source, &mut channel, true).unwrap());
    assert_eq!(source.stage(), Stage::Idle);
    assert_eq!(peer.requests(), [3, 6, 10]);
    peer.reject_open = false;
    assert!(attempt(&mut peer, &mut source, &mut channel, true).unwrap());
}
#[test]
fn small_media_mtu_closes_and_disconnects_before_retry() {
    let mut peer = Peer {
        mtu: 100,
        ..Peer::default()
    };
    let (mut source, mut channel) = setup(&mut peer);
    assert!(!attempt(&mut peer, &mut source, &mut channel, false).unwrap());
    assert_eq!(source.stage(), Stage::Idle);
    assert_eq!(peer.requests(), [3, 6, 8]);
    let disconnects = peer
        .sent
        .iter()
        .filter(|p| {
            let f = Frame::parse(p).unwrap();
            f.cid == 1 && f.payload[0] == 6
        })
        .count();
    assert_eq!(disconnects, 1);
    assert!(
        peer.incoming.is_empty(),
        "disconnect acknowledgement must be consumed before CID reuse"
    );
    assert!(attempt(&mut peer, &mut source, &mut channel, true).unwrap());
}

#[test]
fn close_rejection_aborts_and_disconnects() {
    let mut peer = Peer {
        mtu: 100,
        reject_close: true,
        ..Peer::default()
    };
    let (mut source, mut channel) = setup(&mut peer);
    assert!(!attempt(&mut peer, &mut source, &mut channel, false).unwrap());
    assert_eq!(peer.requests(), [3, 6, 8, 10]);
    assert_eq!(source.stage(), Stage::Idle);
    assert!(peer.incoming.is_empty());
}

#[test]
fn cleanup_failure_and_malformed_ack_are_fatal() {
    for mut peer in [
        Peer {
            mtu: 100,
            reject_open: true,
            fail_abort: true,
            ..Peer::default()
        },
        Peer {
            mtu: 100,
            fail_disconnect: true,
            ..Peer::default()
        },
        Peer {
            mtu: 100,
            malformed_close: true,
            ..Peer::default()
        },
    ] {
        let (mut source, mut channel) = setup(&mut peer);
        assert!(attempt(&mut peer, &mut source, &mut channel, false).is_err());
        assert_eq!(peer.requests().iter().filter(|s| **s == 3).count(), 1);
    }
}

fn all_candidates(choice: avdtp_session::CodecChoice) -> Vec<avdtp_session::Candidate> {
    use bt_avdtp::{Capability, a2dp::FixedCodec};
    // Deliberately list low-quality sinks first: sorting must cover endpoints, not just each endpoint.
    let definitions = [
        (5, vec![0, 0, 0x11, 0x15, 2, 53]),
        (4, FixedCodec::Aptx { hd: false }.capability()),
        (3, FixedCodec::Aptx { hd: true }.capability()),
        (2, vec![0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x10, 1]),
        (6, vec![0, 0xff, 0x2d, 1, 0, 0, 0xaa, 0, 0x10, 1]),
    ];
    definitions
        .into_iter()
        .flat_map(|(sink, bytes)| {
            avdtp_session::candidates(
                choice,
                sink,
                &[
                    Capability {
                        category: 1,
                        bytes: &[],
                    },
                    Capability {
                        category: 7,
                        bytes: &bytes,
                    },
                ],
                48_000,
                None,
                (true, true),
            )
        })
        .collect()
}
fn configured_sinks(peer: &Peer) -> Vec<u8> {
    peer.sent
        .iter()
        .filter_map(|p| {
            let f = Frame::parse(p).unwrap();
            (f.cid == 0x80 && f.payload[0] & 3 == 0 && f.payload[1] == 3).then(|| f.payload[2] >> 2)
        })
        .collect()
}
#[test]
fn auto_recovers_in_rank_order_through_real_prepare_and_cleanup() {
    use bt_avdtp::a2dp::FixedCodec;
    use ldac_core::encode::Quality;
    let mut peer = Peer {
        mtu: 128,
        open_rejects: vec![2],
        config_rejects: vec![6],
        media_mtus: VecDeque::from([100, 128]),
        ..Peer::default()
    };
    let (mut source, mut channel) = setup(&mut peer);
    let prepared = Signalling(&mut peer)
        .select(
            &mut source,
            &mut channel,
            all_candidates(avdtp_session::CodecChoice::Auto),
            |codec, mtu| avdtp_session::validate_live(codec, Quality::Kbps990, false, mtu),
        )
        .unwrap()
        .unwrap();
    assert_eq!(configured_sinks(&peer), [2, 6, 3, 4]);
    assert_eq!((prepared.1).1, Some(FixedCodec::Aptx { hd: false }));
    assert_eq!(peer.requests(), [3, 6, 10, 3, 3, 6, 8, 3, 6]);
    // Routing is shared by configuration, media connect, and disconnect cleanup waits.
    for signal in [1, 2, 12] {
        assert!(peer.sent.iter().any(|p| {
            let f = Frame::parse(p).unwrap();
            f.cid == 0x80 && f.payload[0] & 3 == 2 && f.payload[1] == signal
        }));
    }
    assert!(peer.incoming.is_empty());
}

#[test]
fn explicit_selection_never_falls_back_to_a_different_codec() {
    use avdtp_session::CodecChoice;
    use ldac_core::encode::Quality;
    for choice in [
        CodecChoice::Ldac,
        CodecChoice::Sbc,
        CodecChoice::SbcXq,
        CodecChoice::Aptx,
        CodecChoice::AptxHd,
        CodecChoice::Opus,
        CodecChoice::OpusPipeWire,
    ] {
        let candidates = all_candidates(choice);
        let expected: Vec<_> = candidates.iter().map(|c| c.sink).collect();
        let mut peer = Peer {
            reject_open: true,
            mtu: 672,
            ..Peer::default()
        };
        let (mut source, mut channel) = setup(&mut peer);
        assert!(
            Signalling(&mut peer)
                .select(&mut source, &mut channel, candidates, |codec, mtu| {
                    avdtp_session::validate_live(codec, Quality::Kbps990, false, mtu)
                })
                .unwrap()
                .is_none()
        );
        assert_eq!(configured_sinks(&peer), expected);
    }
}

#[test]
fn live_mtu_validation_matches_packet_headers_and_sbc_configuration() {
    use avdtp_session::validate_live;
    use bt_avdtp::{
        Capability,
        a2dp::{FixedCodec, SbcConfig, SbcOptions},
    };
    use ldac_core::encode::Quality;
    for codec in [
        FixedCodec::Aptx { hd: false },
        FixedCodec::Aptx { hd: true },
    ] {
        let header = if matches!(codec, FixedCodec::Aptx { hd: true }) {
            12
        } else {
            0
        };
        let mtu = (codec.frame_bytes() + header) as u16;
        assert!(validate_live(Some(codec), Quality::Kbps990, false, mtu).is_some());
        assert!(validate_live(Some(codec), Quality::Kbps990, false, mtu - 1).is_none());
    }
    assert!(validate_live(None, Quality::Kbps990, false, 233).is_none());
    let (_, _, quality) = validate_live(None, Quality::Kbps990, true, 233).unwrap();
    assert_eq!(quality, Quality::Kbps660);
    assert!(validate_live(None, Quality::Kbps330, true, 122).is_none());
    let caps = [
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability {
            category: 7,
            bytes: &[0, 0, 0x11, 0x15, 2, 53],
        },
    ];
    let fixed = SbcConfig::select(&caps, false).unwrap();
    let mtu = fixed.frame_bytes() as u16 + 12;
    assert!(
        validate_live(Some(FixedCodec::Sbc(fixed)), Quality::Kbps990, false, mtu).is_none(),
        "fixed negotiated minimum cannot be lowered after SetConfiguration"
    );
    let range = SbcConfig::select_with(&caps, false, SbcOptions::default()).unwrap();
    let (_, fitted, _) =
        validate_live(Some(FixedCodec::Sbc(range)), Quality::Kbps990, false, mtu).unwrap();
    let Some(FixedCodec::Sbc(fitted)) = fitted else {
        panic!()
    };
    assert!(fitted.maximum_bitpool() < range.maximum_bitpool());
    assert_eq!(fitted.minimum_bitpool(), range.minimum_bitpool());
    assert!(fitted.with_bitpool(250).frame_bytes() + 13 <= mtu as usize);
}
#[test]
fn lhdc_v5_is_explicit_only_and_checks_the_encoder_minimum_media_mtu() {
    use avdtp_session::{CodecChoice, candidates, validate_live};
    use bt_avdtp::{Capability, lhdc::LhdcV5Config};
    use ldac_core::encode::Quality;
    let capability = LhdcV5Config::local_capability();
    let caps = [
        Capability {
            category: 1,
            bytes: &[],
        },
        Capability {
            category: 7,
            bytes: &capability,
        },
    ];
    assert!(candidates(CodecChoice::Auto, 2, &caps, 48000, None, (true, true)).is_empty());
    let explicit = candidates(CodecChoice::LhdcV5, 2, &caps, 48000, None, (false, false));
    assert_eq!(explicit.len(), 1);
    assert!(validate_live(explicit[0].codec, Quality::Kbps990, false, 313).is_none());
    assert!(validate_live(explicit[0].codec, Quality::Kbps990, false, 314).is_some());
    assert_eq!(
        avdtp_session::media_payload_limit(explicit[0].codec, 440),
        426
    );
}
