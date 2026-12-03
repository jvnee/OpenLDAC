use ldac_core::encode::Quality;
use native_profile::playback::{
    Adaptive, Command, DeliveryWindow, Latency, Mode, Pressure, Reason, Request, Retry, Settings,
    device_key,
};

#[test]
fn invalid_settings_cannot_alias_a_supported_codec_or_format() {
    for codec in [8, 9, 255] {
        let settings = Settings {
            codec,
            ..Settings::default()
        };
        assert!(Settings::decode(settings.encode()).is_none());
    }
    for codec in [4, 5] {
        assert!(Settings::decode(u32::from_le_bytes([3, codec << 2, 0, 1])).is_none());
    }
    for settings in [
        Settings {
            depth: 4,
            ..Settings::default()
        },
        Settings {
            rate: 8,
            ..Settings::default()
        },
        Settings {
            comparison: 4,
            ..Settings::default()
        },
        Settings {
            bitpool: 1,
            ..Settings::default()
        },
    ] {
        assert!(Settings::decode(settings.encode()).is_none());
    }
}

#[test]
fn lhdc_preferences_require_v7_without_reusing_the_sony_backend_id() {
    let value = Settings {
        codec: 7,
        ..Settings::default()
    };
    assert!(!value.is_ldac());
    assert_eq!(Settings::decode(value.encode()), Some(value));
    let mut packed = value.encode().to_le_bytes();
    packed[0] = 6;
    assert!(Settings::decode(u32::from_le_bytes(packed)).is_none());
    let mut request = [0; 24];
    request[..4].copy_from_slice(b"OLDC");
    request[4] = 7;
    request[5] = 1;
    request[8] = 1;
    request[12] = 7;
    request[16..].copy_from_slice(&17u64.to_le_bytes());
    assert!(Request::decode(&request).is_some());
    request[4] = 6;
    assert!(Request::decode(&request).is_none());
    request[4] = 7;
    request[12] = 8;
    assert!(Request::decode(&request).is_none());
}

#[test]
fn adaptive_ignores_an_isolated_slow_send_but_tracks_recurring_pressure() {
    use std::time::Duration;
    let mut delivery = DeliveryWindow::default();
    for index in 0..180 {
        delivery.record(
            Duration::ZERO,
            Duration::from_millis(if index == 0 { 12 } else { 1 }),
        );
    }
    assert_eq!(delivery.pressure(false, false), Pressure::Clear);
    for _ in 0..4 {
        delivery.record(Duration::ZERO, Duration::from_millis(12));
    }
    assert_eq!(delivery.pressure(false, false), Pressure::Strained);
    assert_eq!(delivery.pressure(true, false), Pressure::Critical);
    let mut policy = Adaptive::new(Mode::Auto, Quality::Kbps990);
    for _ in 0..3 {
        policy.observe_delivery(true, Pressure::Strained);
        policy.observe_delivery(true, Pressure::Clear);
    }
    assert_eq!(policy.quality(), Quality::Kbps660);
    assert_eq!(
        policy.observe_delivery(true, Pressure::Critical),
        Quality::Kbps330
    );
}

#[test]
fn failed_quality_probes_back_off_instead_of_repeating_every_thirty_seconds() {
    let mut policy = Adaptive::new(Mode::Auto, Quality::Kbps990);
    policy.observe_delivery(true, Pressure::Critical);
    for _ in 0..30 {
        policy.observe_delivery(true, Pressure::Clear);
    }
    assert_eq!(policy.quality(), Quality::Kbps990);
    policy.observe_delivery(true, Pressure::Critical);
    for _ in 0..59 {
        assert_eq!(
            policy.observe_delivery(true, Pressure::Clear),
            Quality::Kbps660
        );
    }
    assert_eq!(
        policy.observe_delivery(true, Pressure::Clear),
        Quality::Kbps990
    );
    policy.observe_delivery(true, Pressure::Critical);
    for _ in 0..119 {
        assert_eq!(
            policy.observe_delivery(true, Pressure::Clear),
            Quality::Kbps660
        );
    }
    assert_eq!(
        policy.observe_delivery(true, Pressure::Clear),
        Quality::Kbps990
    );
    let mut locked = Adaptive::new(Mode::High, Quality::Kbps990);
    for _ in 0..100 {
        assert_eq!(
            locked.observe_delivery(true, Pressure::Critical),
            Quality::Kbps990
        );
    }
}

#[test]
fn only_transport_timeouts_reduce_the_tier_retained_for_reconnect() {
    use std::io::{Error, ErrorKind};
    let mut policy = Adaptive::new(Mode::Auto, Quality::Kbps990);
    for kind in [
        ErrorKind::NotConnected,
        ErrorKind::Interrupted,
        ErrorKind::PermissionDenied,
    ] {
        assert_eq!(policy.send_failed(&Error::from(kind)), Quality::Kbps990);
    }
    assert_eq!(
        policy.send_failed(&Error::from_raw_os_error(121)),
        Quality::Kbps660
    );
    assert_eq!(
        policy.send_failed(&Error::from(ErrorKind::TimedOut)),
        Quality::Kbps330
    );
    let mut locked = Adaptive::new(Mode::High, Quality::Kbps990);
    assert_eq!(
        locked.send_failed(&Error::from_raw_os_error(1460)),
        Quality::Kbps990
    );
}

#[test]
fn pressure_at_the_probe_boundary_keeps_failed_probe_attribution() {
    let mut policy = Adaptive::new(Mode::Auto, Quality::Kbps990);
    policy.observe_delivery(true, Pressure::Critical);
    for _ in 0..39 {
        policy.observe_delivery(true, Pressure::Clear);
    }
    policy.observe_delivery(true, Pressure::Strained);
    policy.observe_delivery(true, Pressure::Strained);
    assert_eq!(policy.quality(), Quality::Kbps660);
    for _ in 0..59 {
        assert_eq!(
            policy.observe_delivery(true, Pressure::Clear),
            Quality::Kbps660
        );
    }
    assert_eq!(
        policy.observe_delivery(true, Pressure::Clear),
        Quality::Kbps990
    );
}

#[test]
fn preferences_round_trip_and_reject_unknown_fields() {
    for codec in 0..=7 {
        for bitpool in [0, 2, 27, 53, 61, 128, 250] {
            for sbc_override in [false, true] {
                let settings = Settings {
                    codec,
                    bitpool,
                    sbc_override,
                    ..Default::default()
                };
                assert_eq!(Settings::decode(settings.encode()), Some(settings));
            }
        }
    }
    for codec in 0..=7 {
        let value = Settings {
            codec,
            ..Default::default()
        };
        assert_eq!(Settings::decode(value.encode()), Some(value));
    }
    assert!(
        Settings::decode(
            Settings {
                codec: 8,
                ..Default::default()
            }
            .encode()
        )
        .is_none()
    );
    for mode in [Mode::Auto, Mode::High, Mode::Balanced, Mode::Stable] {
        for latency in [Latency::Stable, Latency::Balanced, Latency::Responsive] {
            for enabled in [false, true] {
                let settings = Settings {
                    mode,
                    latency,
                    enabled,
                    depth: 0,
                    rate: 0,
                    comparison: 0,
                    codec: 0,
                    bitpool: 0,
                    sbc_override: false,
                };
                assert_eq!(Settings::decode(settings.encode()), Some(settings));
            }
        }
    }
    for value in [0, 0x01000401, 0x01030001, 0x02000001, u32::MAX] {
        assert!(Settings::decode(value).is_none(), "{value:#x}");
    }
}

#[test]
fn aptx_preferences_preserve_format_bits_and_legacy_requests_stay_bounded() {
    for codec in 0..=7 {
        for rate in 0..=4 {
            let settings = Settings {
                codec,
                rate,
                depth: 3,
                bitpool: 250,
                sbc_override: true,
                ..Default::default()
            };
            assert_eq!(Settings::decode(settings.encode()), Some(settings));
        }
    }
    let old = Settings::decode(u32::from_le_bytes([4, 12, 0x4c, 1])).unwrap();
    assert_eq!((old.codec, old.rate, old.depth), (3, 4, 3));
    let mut request = [0; 24];
    request[..4].copy_from_slice(b"OLDC");
    request[4] = 5;
    request[5] = 1;
    request[8] = 1;
    request[12] = 5;
    request[16] = 17;
    let Command::Set(settings) = Request::decode(&request).unwrap().command else {
        panic!("expected preferences");
    };
    assert_eq!(settings.codec, 5);
    request[4] = 4;
    assert!(Request::decode(&request).is_none());
    request[4] = 5;
    request[12] = 6;
    assert!(Request::decode(&request).is_none());
}

#[test]
fn changing_sbc_bitpool_or_override_does_not_restart_the_audio_channel() {
    use native_profile::playback::Control;
    let control = Control::default();
    control.bind(17, || Settings {
        codec: 1,
        ..Default::default()
    });
    let generation = control.generation();
    for sbc_override in [true, false] {
        let settings = Settings {
            codec: 1,
            bitpool: 27,
            sbc_override,
            ..Default::default()
        };
        assert_eq!(
            control.handle(
                Request {
                    key: 17,
                    command: Command::Set(settings)
                },
                |_, _| Ok(())
            )[5],
            0
        );
        assert_eq!(control.generation(), generation);
        assert_eq!(control.settings(), settings);
    }
}

#[test]
fn format_preferences_migrate_and_round_trip_without_aliasing_reserved_bits() {
    let migrated = Settings::decode(u32::from_le_bytes([1, 2, 1, 1])).unwrap();
    assert_eq!(
        (
            migrated.mode,
            migrated.latency,
            migrated.depth,
            migrated.rate,
            migrated.comparison
        ),
        (Mode::Balanced, Latency::Balanced, 0, 0, 0)
    );
    for depth in 0..=3 {
        for rate in 0..=4 {
            for comparison in 0..=2 {
                let value = Settings {
                    depth,
                    rate,
                    comparison,
                    ..Settings::default()
                };
                assert_eq!(Settings::decode(value.encode()), Some(value));
            }
        }
    }
    assert!(Settings::decode(u32::from_le_bytes([2, 0, 0x80, 1])).is_none());
    assert!(Settings::decode(u32::from_le_bytes([2, 0, 0x50, 1])).is_none());
    assert!(Settings::decode(u32::from_le_bytes([2, 0, 0, 6])).is_none());
    assert_eq!(
        Settings {
            rate: 4,
            depth: 3,
            ..Settings::default()
        }
        .sample_rate(),
        Some(96_000)
    );
}
#[test]
fn adaptive_requires_sustained_pressure_and_recovers_slowly() {
    let mut policy = Adaptive::new(Mode::Auto, Quality::Kbps990);
    assert_eq!(policy.observe(true, true), Quality::Kbps990);
    assert_eq!(policy.observe(true, true), Quality::Kbps660);
    assert_eq!(policy.reason(Quality::Kbps990), Reason::DeliveryPressure);
    for _ in 0..29 {
        assert_eq!(policy.observe(true, false), Quality::Kbps660);
    }
    assert_eq!(policy.observe(true, false), Quality::Kbps990);
    assert_eq!(policy.reason(Quality::Kbps660), Reason::RecoveringQuality);
    for _ in 0..4 {
        policy.observe(true, true);
    }
    assert_eq!(policy.quality(), Quality::Kbps330);
    for _ in 0..1000 {
        policy.observe(false, false);
    }
    assert_eq!(policy.quality(), Quality::Kbps330);
}
#[test]
fn locks_and_mtu_ceiling_are_respected() {
    let mut locked = Adaptive::new(Mode::High, Quality::Kbps660);
    assert_eq!(locked.reason(locked.quality()), Reason::MediaLimit);
    for _ in 0..1000 {
        assert_eq!(locked.observe(true, true), Quality::Kbps660);
    }
    locked.set_mode(Mode::Stable);
    assert_eq!(locked.quality(), Quality::Kbps330);
    assert_eq!(locked.reason(locked.quality()), Reason::Selected);
    locked.set_mode(Mode::Auto);
    for _ in 0..100 {
        locked.observe(true, false);
    }
    assert_eq!(locked.quality(), Quality::Kbps660);
    assert_eq!(locked.reason(locked.quality()), Reason::MediaLimit);
}

#[test]
fn reconnect_retains_a_reduced_auto_tier_and_a_new_device_resets_it() {
    use native_profile::playback::{Control, Reason};
    let control = Control::default();
    control.bind(17, Settings::default);
    control.effective(Quality::Kbps330, Reason::DeliveryPressure);
    let policy = Adaptive::resume(Mode::Auto, Quality::Kbps990, control.quality());
    assert_eq!(policy.quality(), Quality::Kbps330);
    assert_eq!(
        Adaptive::resume(Mode::High, Quality::Kbps990, Quality::Kbps330).quality(),
        Quality::Kbps990
    );
    control.bind(18, Settings::default);
    assert_eq!(control.quality(), Quality::Kbps990);
}
#[test]
fn latency_presets_keep_the_tested_default_and_bound_memory() {
    assert_eq!(
        (Latency::Stable.capture_ms(), Latency::Stable.sender_ms()),
        (40, 32)
    );
    assert_eq!(
        (
            Latency::Balanced.capture_ms(),
            Latency::Balanced.sender_ms()
        ),
        (25, 20)
    );
    assert_eq!(
        (
            Latency::Responsive.capture_ms(),
            Latency::Responsive.sender_ms()
        ),
        (15, 10)
    );
    for latency in [Latency::Stable, Latency::Balanced, Latency::Responsive] {
        assert!(latency.maximum_pcm_ms() > latency.capture_ms());
        assert!(latency.maximum_pcm_ms() <= 125);
    }
}
#[test]
fn identity_is_case_independent_scoped_and_never_exposed_as_an_address() {
    let key = device_key("0123456789AB").unwrap();
    assert_eq!(
        device_key("bthenum#{service}#7&0&0123456789ab_c00000000#{class}"),
        Some(key)
    );
    assert_eq!(device_key("BTHENUM\\DEV_0123456789AB\\test"), Some(key));
    assert_ne!(device_key("1023456789AB"), Some(key));
    assert!(device_key("anything0123456789ABanything").is_none());
    assert!(device_key("000000000000").is_none());
}
#[test]
fn protocol_rejects_partial_oversized_and_reserved_input() {
    let mut bytes = [0; 24];
    bytes[..4].copy_from_slice(b"OLDC");
    bytes[4] = 4;
    assert_eq!(Request::decode(&bytes).unwrap().command, Command::Get);
    bytes[5] = 1;
    bytes[8] = 1;
    bytes[16..].copy_from_slice(&17_u64.to_le_bytes());
    assert_eq!(
        Request::decode(&bytes),
        Some(Request {
            key: 17,
            command: Command::Set(Settings::default())
        })
    );
    bytes[13] = 1;
    assert!(Request::decode(&bytes).is_none());
    bytes[13] = 0;
    bytes[8] = 2;
    assert!(Request::decode(&bytes).is_none());
    bytes[8] = 1;
    assert!(Request::decode(&bytes[..23]).is_none());
    assert!(Request::decode(&[0; 25]).is_none());
    bytes[5] = 99;
    assert!(Request::decode(&bytes).is_none());
}
#[test]
fn retry_is_bounded_and_resets_after_success() {
    let mut retry = Retry::default();
    assert_eq!(
        (0..7).map(|_| retry.failed()).collect::<Vec<_>>(),
        vec![250, 500, 1000, 2000, 5000, 5000, 5000]
    );
    retry.reset();
    assert_eq!(retry.failed(), 250);
}

#[test]
fn control_is_device_scoped_and_applies_only_durable_settings() {
    use native_profile::playback::Control;
    let control = Control::default();
    control.bind(17, Settings::default);
    let changed = Settings {
        mode: Mode::Balanced,
        latency: Latency::Responsive,
        enabled: false,
        depth: 0,
        rate: 0,
        comparison: 0,
        codec: 0,
        bitpool: 0,
        sbc_override: false,
    };
    let wrong = control.handle(
        Request {
            key: 18,
            command: Command::Set(changed),
        },
        |_, _| panic!("wrong device must not persist"),
    );
    assert_eq!(wrong[5], 3);
    let failed = control.handle(
        Request {
            key: 17,
            command: Command::Set(changed),
        },
        |_, _| Err(std::io::Error::other("disk failure")),
    );
    assert_eq!(failed[5], 2);
    assert_eq!(control.settings(), Settings::default());
    let saved = control.handle(
        Request {
            key: 17,
            command: Command::Set(changed),
        },
        |key, settings| {
            assert_eq!((key, settings), (17, changed));
            Ok(())
        },
    );
    assert_eq!(saved[5], 0);
    assert_eq!(control.settings(), changed);
    control.bind(17, || panic!("same binding retains its live settings"));
    control.bind(18, Settings::default);
    assert_eq!(control.settings(), Settings::default());
    let reply = control.handle(
        Request {
            key: 0,
            command: Command::Get,
        },
        |_, _| panic!("GET is read only"),
    );
    assert_eq!(&reply[..5], b"OLDR\x04");
    assert_eq!(u64::from_le_bytes(reply[16..24].try_into().unwrap()), 18);
}
