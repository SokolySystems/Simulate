use super::*;
use flightbag_core::SuaKind;
use serde_json::Value;

fn special_use(key: &str, name: &str, lower: i32, upper: VerticalLimit) -> DecodedAirspaceFeature {
    let mut f = synth_feat(
        key,
        key,
        name,
        ControlledAirspaceClass::ClassB,
        ControlledLocalType::ClassB,
        "full",
        lower,
        false,
        upper.value_ft,
        false,
        None,
        rect_poly(37.78, -75.52, 37.95, -75.41),
    );
    let kind = if key.starts_with('W') {
        SuaKind::Warning
    } else {
        SuaKind::Restricted
    };
    f.volume.classification = AirspaceClassification::SpecialUse(kind);
    f.volume.upper = upper;
    f
}

#[test]
fn tile_inspection_resolves_only_the_bands_containing_the_pick() {
    use super::super::AirspacePoint;
    let point = AirspacePoint::new(37.86, -75.49).unwrap();
    let levels: Vec<u8> = point.tiles(2, 10).map(|(z, _, _)| z).collect();
    assert_eq!(levels, [8, 7, 6, 5, 4, 3, 2]);
    assert_eq!(point.tiles(9, 10).next().unwrap().0, 9);
    assert_eq!(point.tiles(2, 6).next().unwrap().0, 6);
    assert!(point.tiles(8, 7).next().is_none());
    assert!(AirspacePoint::new(f64::NAN, 0.0).is_none());
    let features = [
        special_use("R-6604B", "HIGH", 10000, VerticalLimit::unlimited(60_000)),
        special_use("W-155A", "LOW", 0, VerticalLimit::flight_level(600)),
    ];
    let hits = point.nasr_hits(&features);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].upper_datum, "fl");
    assert_eq!(hits[1].upper_datum, "unl");
    let outside = AirspacePoint::new(40.77, -73.99).unwrap();
    assert!(outside.nasr_hits(&features).is_empty());
}

#[test]
fn identical_numeric_tops_retain_distinct_aviation_references() {
    for (id, upper, expected) in [
        ("R-6604B", VerticalLimit::unlimited(60_000), "UNL"),
        ("W-155A", VerticalLimit::flight_level(600), "FL600"),
        ("R-TEST", VerticalLimit::msl_ft(60_000), "60,000' MSL"),
        ("R-2535B", VerticalLimit::msl_ft(100_000), "100,000' MSL"),
    ] {
        let mut f = special_use(id, id, 0, upper);
        f.display_upper_ft = Some(18_000);
        let hits = merge_point_hits(&[&f], (37.86, -75.49), None);
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        assert_eq!(hit.altitude_summary, format!("SFC - {expected}"));
        let geo: Value = serde_json::from_str(&hit.outline_geojson).unwrap();
        let p = &geo["features"][0]["properties"];
        assert_eq!(p["lower_m"], 0.);
        assert_eq!(p["upper_m"], upper.metres());
        assert_eq!(p["lower_datum"], "agl");
        assert_eq!(p["upper_datum"], "msl");
        assert_eq!(p["source_upper_datum"], upper.datum.tag());
        assert_eq!(p["has_floor_rim"], false);
    }
}

#[test]
fn adjacent_named_sectors_keep_their_published_ranges() {
    let low = special_use("W-220B", "W-220B LOW", 0, VerticalLimit::msl_ft(2_000));
    let high = special_use(
        "W-220B",
        "W-220B HIGH",
        2_000,
        VerticalLimit::msl_ft(10_000),
    );
    let hits = merge_point_hits(&[&low, &high], (37.86, -75.49), None);
    assert_eq!(hits.len(), 2);
    assert!(
        hits.iter()
            .any(|h| h.altitude_summary == "SFC - 2,000' MSL")
    );
    assert!(
        hits.iter()
            .any(|h| h.altitude_summary == "2,000' MSL - 10,000' MSL")
    );
}

#[test]
fn transition_step_is_agl_while_inspector_reports_the_sector() {
    let mut f = synth_feat(
        "E5",
        "E5",
        "TRANSITION",
        ControlledAirspaceClass::ClassE,
        ControlledLocalType::ClassE5Transition,
        "full",
        700,
        false,
        18_000,
        false,
        None,
        rect_poly(37.78, -75.52, 37.95, -75.41),
    );
    f.volume.lower = VerticalLimit::agl_ft(700);
    f.display_upper_datum = AltitudeDatum::Agl;
    f.display_upper_ft = Some(1_200);
    let hits = merge_point_hits(&[&f], (37.86, -75.49), None);
    assert_eq!(hits[0].altitude_summary, "700' AGL - 18,000' MSL");
    let geo: Value = serde_json::from_str(&hits[0].outline_geojson).unwrap();
    let p = &geo["features"][0]["properties"];
    assert_eq!(p["upper_m"], 5486.4);
    assert_eq!(p["display_upper_m"], 365.76);
    assert_eq!(p["display_upper_datum"], "agl");
}

#[test]
fn precedence_requires_comparable_datum_and_respects_exclusive_shelf() {
    let poly = rect_poly(40.7, -74.5, 40.9, -74.3);
    let d = d_feat("full", 0, 2700, false, 2700, poly.clone());
    let mut b = b_feat("floor", 1800, true, 7000, poly);
    let summary = |over: &DecodedAirspaceFeature| {
        merge_point_hits(&[&d, over], (40.78, -74.35), None)
            .into_iter()
            .find(|h| h.class_code == "D")
            .unwrap()
            .altitude_summary
    };
    assert_eq!(summary(&b), "SFC - 1,800' MSL");
    b.volume.lower = VerticalLimit::agl_ft(1800);
    assert_eq!(summary(&b), "SFC - 2,700' MSL");
    b.volume.lower = VerticalLimit::flight_level(18);
    assert_eq!(summary(&b), "SFC - 2,700' MSL");
}

#[test]
fn non_numeric_top_never_labels_the_chart_step_as_a_ceiling() {
    use crate::airspace::pmtiles::CeilingSource;
    let mut e = synth_feat(
        "E5",
        "E5",
        "TRANSITION",
        ControlledAirspaceClass::ClassE,
        ControlledLocalType::ClassE5Transition,
        "full",
        700,
        false,
        18_000,
        false,
        None,
        rect_poly(37.78, -75.52, 37.95, -75.41),
    );
    e.volume.lower = VerticalLimit::agl_ft(700);
    e.display_upper_datum = AltitudeDatum::Agl;
    e.display_upper_ft = Some(1200);
    for (source, datum, description) in [
        (CeilingSource::AndAbove, "aa", "700' AGL and above"),
        (
            CeilingSource::Unspecified,
            "unspecified",
            "700' AGL - ceiling unspecified",
        ),
    ] {
        e.ceiling_source = source;
        let hits = merge_point_hits(&[&e], (37.86, -75.49), None);
        assert_eq!(hits[0].altitude_summary, description);
        assert_eq!(hits[0].upper_datum, datum);
        let geo: Value = serde_json::from_str(&hits[0].outline_geojson).unwrap();
        let p = &geo["features"][0]["properties"];
        assert_eq!(p["source_upper_datum"], datum);
        assert_eq!(p["display_upper_m"], 365.76);
        assert_eq!(p["display_upper_datum"], "agl");
    }
}

#[test]
fn point_inspection_preserves_clearance_and_exact_exclusive_height() {
    let mut special = special_use(
        "R-TEST",
        "TEST",
        11000,
        VerticalLimit::flight_level(180).with_exclusive(true),
    );
    special.terrain_limits.lower_min_agl_ft = Some(3000);
    let mut other = special.clone();
    other.terrain_limits.lower_min_agl_ft = Some(500);
    let hits = merge_point_hits(&[&special, &other], (37.86, -75.49), None);
    assert_eq!(hits.len(), 2);
    let hit = hits
        .iter()
        .find(|h| h.altitude_summary.contains("3,000' AGL"))
        .unwrap();
    assert_eq!(
        hit.altitude_summary,
        "MAX(11,000' MSL, 3,000' AGL) - <FL180"
    );
    let geo: Value = serde_json::from_str(&hit.outline_geojson).unwrap();
    let props = &geo["features"][0]["properties"];
    assert_eq!(props["lower_min_agl_ft"], 3000);
    assert!(props.get("upper_min_agl_ft").is_none());
    assert_eq!(props["lower_exclusive"], false);
    assert_eq!(props["upper_exclusive"], true);
    assert_eq!(props["source_upper_datum"], "fl");
}
