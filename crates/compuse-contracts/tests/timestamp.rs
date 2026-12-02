use compuse_contracts::{UnrepresentableInstant, UtcInstant};

#[test]
fn unix_values_round_trip() {
    for (seconds, nanos) in [
        (0, 0),
        (1_767_225_600, 123_456_700),
        (-1, 999_999_900),
        (-62_135_596_800, 0),
        (253_402_300_799, 999_999_900),
    ] {
        let instant = UtcInstant::from_unix(seconds, nanos).unwrap();
        assert_eq!(
            (instant.unix_seconds(), instant.unix_nanos()),
            (seconds, nanos)
        );
    }
}

#[test]
fn range_matches_the_representable_bounds() {
    assert_eq!(
        UtcInstant::from_unix(-62_135_596_800, 0).unwrap(),
        UtcInstant::MIN
    );
    assert_eq!(
        UtcInstant::from_unix(253_402_300_799, 999_999_900).unwrap(),
        UtcInstant::MAX
    );
    assert_eq!(
        UtcInstant::from_unix(-62_135_596_801, 0),
        Err(UnrepresentableInstant)
    );
    assert_eq!(
        UtcInstant::from_unix(253_402_300_800, 0),
        Err(UnrepresentableInstant)
    );
    assert_eq!(
        UtcInstant::from_unix(i64::MAX, 0),
        Err(UnrepresentableInstant)
    );
    assert_eq!(
        UtcInstant::from_unix(i64::MIN, 0),
        Err(UnrepresentableInstant)
    );
}

#[test]
fn nanos_must_be_in_range_and_whole_ticks() {
    for nanos in [-1, 1_000_000_000, 50, 1] {
        assert_eq!(
            UtcInstant::from_unix(0, nanos),
            Err(UnrepresentableInstant),
            "{nanos}"
        );
    }
}

#[test]
fn ticks_are_bounded() {
    assert_eq!(UtcInstant::from_ticks(-1), Err(UnrepresentableInstant));
    assert_eq!(UtcInstant::from_ticks(0).unwrap(), UtcInstant::MIN);
    assert_eq!(
        UtcInstant::from_unix(0, 0).unwrap().ticks(),
        621_355_968_000_000_000
    );
}

#[test]
fn now_is_within_range_and_after_2025() {
    let now = UtcInstant::now();
    assert!(now.unix_seconds() > 1_735_689_600);
    assert!(now <= UtcInstant::MAX);
}
