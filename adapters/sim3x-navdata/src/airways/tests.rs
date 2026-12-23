use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::AirwayLevel;

use super::{AirwayFix, Airways};
use crate::fixtures::delaware_pack;

fn idents(fixes: &[AirwayFix]) -> Vec<&str> {
    fixes.iter().map(|fix| fix.ident.as_str()).collect()
}

#[test]
fn an_airway_is_flown_either_way() {
    let airways = Airways::read(&delaware_pack()).expect("the fixture is a pack");
    let between = |from, to| airways.between("V16", from, to);
    assert_eq!(idents(&between("ENO", "VCN")), ["ENO", "BRIEF", "VCN"]);
    assert_eq!(idents(&between("VCN", "BRIEF")), ["VCN", "BRIEF"]);
    assert_eq!(idents(&between("VCN", "VCN")), ["VCN"]);
    assert_eq!(
        between("ENO", "VCN")[0].at,
        LatLon::new(39.231_647, -75.515_969)
    );
}

#[test]
fn an_airway_is_not_flown_across_a_gap() {
    let airways = Airways::read(&delaware_pack()).expect("the fixture is a pack");
    assert!(airways.between("V16", "PSK", "ENO").is_empty());
    assert_eq!(idents(airways.through("V16", "PSK")), ["PSK"]);
    assert_eq!(
        idents(airways.through("V16", "BRIEF")),
        ["ENO", "BRIEF", "VCN"]
    );
    assert!(airways.through("V16", "HADIN").is_empty());
    assert!(airways.through("V17", "ENO").is_empty());
}

#[test]
fn the_legs_of_the_airways_of_a_level_are_found_by_either_end() {
    let airways = Airways::read(&delaware_pack()).expect("the fixture is a pack");
    let cedar_lake = LatLon::new(39.537_672, -74.967_144);
    let low = |radius_nm, limit| airways.legs_near(cedar_lake, radius_nm, AirwayLevel::Low, limit);
    let legs = low(5.0, 9);
    assert_eq!(legs.len(), 1, "{legs:?}");
    assert_eq!(legs[0].route, "V16");
    assert_eq!(idents(&legs[0].ends), ["BRIEF", "VCN"]);
    assert_eq!(legs[0].ends[1].at, cedar_lake);
    assert_eq!(low(60.0, 9).len(), 2);
    // With room for one it is the nearest, though not the first of its airway.
    assert_eq!(low(60.0, 1), legs);

    let high = airways.legs_near(cedar_lake, 5.0, AirwayLevel::High, 9);
    assert_eq!(high.len(), 1, "{high:?}");
    assert_eq!(high[0].route, "J42");
}

#[test]
fn an_altitude_that_is_not_published_is_not_nought() {
    let airways = Airways::read(&delaware_pack()).expect("the fixture is a pack");
    let minimums: Vec<Option<f64>> = airways
        .between("V16", "ENO", "VCN")
        .iter()
        .map(|fix| fix.minimum_ft)
        .collect();
    assert_eq!(minimums, [Some(1_800.0), None, None]);
}

#[test]
fn a_pack_cut_short_is_refused() {
    let pack = delaware_pack();
    for length in [0, 10, 47, 60, 100] {
        assert!(Airways::read(&pack[..length]).is_none(), "{length} bytes");
    }
}
