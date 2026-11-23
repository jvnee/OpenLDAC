use bt_hci::adaptive::AdaptiveBitrate;

#[test]
fn backs_off_two_tiers_and_recovers_gradually() {
    let mut adaptive = AdaptiveBitrate::default();
    assert_eq!(adaptive.observe(true), 990);
    assert_eq!(adaptive.observe(true), 660);
    assert_eq!(adaptive.observe(true), 660);
    assert_eq!(adaptive.observe(true), 330);
    assert_eq!(adaptive.observe(true), 330);
    for _ in 0..7 {
        assert_eq!(adaptive.observe(false), 330);
    }
    assert_eq!(adaptive.observe(false), 660);
    for _ in 0..7 {
        assert_eq!(adaptive.observe(false), 660);
    }
    assert_eq!(adaptive.observe(false), 990);
}

#[test]
fn intermittent_dips_do_not_lower_the_bitrate() {
    let mut adaptive = AdaptiveBitrate::default();
    for weak in [true, false].into_iter().cycle().take(30) {
        assert_eq!(adaptive.observe(weak), 990);
    }
}
