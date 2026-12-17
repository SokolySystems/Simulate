use super::{MvtVal, RawLayer, build_volume_from_tags};
use flightbag_core::{AltitudeDatum, VerticalLimit};

fn try_decode(tags: &[(&str, MvtVal)]) -> Option<super::DecodedAirspaceFeature> {
    let layer = RawLayer {
        keys: tags.iter().map(|(key, _)| *key).collect(),
        values: tags.iter().map(|(_, v)| v.clone()).collect(),
        ..RawLayer::default()
    };
    let indices: Vec<_> = (0..tags.len() as u64).flat_map(|i| [i, i]).collect();
    build_volume_from_tags(&layer, &indices, (10, 300, 380), Vec::new())
}

fn decode(tags: &[(&str, MvtVal)]) -> super::DecodedAirspaceFeature {
    try_decode(tags).unwrap()
}

fn tag(s: &str) -> MvtVal {
    MvtVal::Str(s.to_owned())
}

#[test]
fn source_datum_wins_in_both_tag_orders_and_ignores_portrayal_caps() {
    for (reference, expected) in [
        ("unl", AltitudeDatum::Unlimited),
        ("fl", AltitudeDatum::FlightLevel),
        ("msl", AltitudeDatum::Msl),
    ] {
        let mut fields = [
            ("class", tag("R")),
            ("source_upper_datum", tag(reference)),
            ("source_lower_datum", tag("fl")),
            ("lower_ft", MvtVal::Num(35_000.0)),
            ("lower_datum", tag("msl")),
            ("upper_datum", tag("msl")),
            ("display_upper_m", MvtVal::Num(5486.4)),
            ("display_upper_datum", tag("agl")),
            ("upper_ft", MvtVal::Num(60_000.0)),
        ];
        let f = decode(&fields);
        fields.reverse();
        assert_eq!(decode(&fields), f);
        assert_eq!(f.volume.lower, VerticalLimit::flight_level(350));
        assert_eq!(f.volume.upper.datum, expected);
        assert_eq!(f.volume.upper.value_ft, 60_000);
        assert_eq!(f.transition_ceiling(), None);
    }
}

#[test]
fn untagged_numeric_ceiling_is_never_inferred_to_be_open_or_a_flight_level() {
    for ft in [18_000, 60_000, 99_999, 100_000] {
        let f = decode(&[
            ("source_lower_datum", tag("sfc")),
            ("upper_ft", MvtVal::Num(f64::from(ft))),
            ("upper_datum", tag("msl")),
        ]);
        assert_eq!(f.volume.upper, VerticalLimit::msl_ft(ft));
    }
}

#[test]
fn sector_ceiling_does_not_stretch_the_first_wall_or_shift_an_exclusive_floor() {
    let f = decode(&[
        ("class", tag("B")),
        ("part", tag("floor")),
        ("lower_datum", tag("msl")),
        ("lower_ft", MvtVal::Num(1_100.0)),
        ("lower_exclusive", MvtVal::Bool(true)),
        ("upper_ft", MvtVal::Num(1_200.0)),
        ("sector_upper_ft", MvtVal::Num(7_000.0)),
        ("sector_upper_datum", tag("msl")),
    ]);
    assert_eq!(
        f.volume.lower,
        VerticalLimit::msl_ft(1_100).with_exclusive(true)
    );
    assert_eq!(f.volume.upper, VerticalLimit::msl_ft(1_200));
    assert_eq!(f.sector_ceiling(), VerticalLimit::msl_ft(7_000));
}

#[test]
fn transition_shading_does_not_replace_the_sector_ceiling() {
    let f = decode(&[
        ("class", tag("E")),
        ("source_lower_datum", tag("sfc")),
        ("upper_ft", MvtVal::Num(18_000.0)),
        ("upper_datum", tag("msl")),
        ("display_upper_datum", tag("agl")),
        ("display_upper_m", MvtVal::Num(365.76)),
    ]);
    assert_eq!(f.volume.upper, VerticalLimit::msl_ft(18_000));
    assert_eq!(f.transition_ceiling(), Some(VerticalLimit::agl_ft(1_200)));
}

#[test]
fn missing_numbers_and_bad_references_cannot_masquerade_as_zero_msl() {
    let mut tags = vec![
        ("source_lower_datum", tag("sfc")),
        ("upper_datum", tag("msl")),
    ];
    assert!(try_decode(&tags).is_none());
    tags.push(("upper_ft", MvtVal::Num(f64::NAN)));
    assert!(try_decode(&tags).is_none());
    tags.push(("upper_m", MvtVal::Num(396.24)));
    assert_eq!(decode(&tags).volume.upper, VerticalLimit::msl_ft(1300));
    tags.push(("source_upper_datum", tag("unknown")));
    assert!(try_decode(&tags).is_none());
    let unl = decode(&[
        ("source_lower_datum", tag("sfc")),
        ("source_upper_datum", tag("UNLTD")),
    ]);
    assert_eq!(unl.volume.lower, VerticalLimit::SURFACE);
    assert_eq!(unl.volume.upper.datum, AltitudeDatum::Unlimited);
}

#[test]
fn agl_clearance_supplements_only_an_msl_limit() {
    let mut fields = [
        ("source_lower_datum", tag("msl")),
        ("lower_ft", MvtVal::Num(11000.0)),
        ("lower_min_agl_ft", MvtVal::Num(3000.0)),
        ("source_upper_datum", tag("msl")),
        ("upper_ft", MvtVal::Num(18000.0)),
        ("upper_min_agl_ft", MvtVal::Num(5000.0)),
    ];
    let f = decode(&fields);
    assert_eq!(f.volume.lower, VerticalLimit::msl_ft(11000));
    assert_eq!(f.terrain_limits.lower_min_agl_ft, Some(3000));
    assert_eq!(f.terrain_limits.upper_min_agl_ft, Some(5000));
    fields[0].1 = tag("fl");
    assert!(try_decode(&fields).is_none());
    fields[0].1 = tag("msl");
    fields[2].1 = MvtVal::Num(-2.);
    assert!(try_decode(&fields).is_none());
}
