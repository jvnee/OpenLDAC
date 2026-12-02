use ldac_core::encode::Quality;
use native_profile::playback::{
    Adaptive, Command, Latency, Mode, Reason, Request, Retry, Settings, device_key,
};

#[test]
fn preferences_round_trip_and_reject_unknown_fields() {
    for mode in [Mode::Auto, Mode::High, Mode::Balanced, Mode::Stable] {
        for latency in [Latency::Stable, Latency::Balanced, Latency::Responsive] {
            for enabled in [false, true] {
                let settings = Settings {
                    mode,
                    latency,
                    enabled,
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
    bytes[4] = 1;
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
    bytes[9] = 1;
    assert!(Request::decode(&bytes).is_none());
    bytes[9] = 0;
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
    assert_eq!(&reply[..5], b"OLDR\x01");
    assert_eq!(u64::from_le_bytes(reply[16..24].try_into().unwrap()), 18);
}
