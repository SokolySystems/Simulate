//! Preserve the vertical references of a structured restriction through the briefing overlay.

use flightdeck_briefing::{
    BriefingAltitudeReference as Ref, BriefingFilterGroup, BriefingItemFilter, NgbParseContext,
    build_geojson, has_altitude_conflict, parse_attention_items, volume_for_item,
};
use serde_json::{Value, json};
use std::collections::HashSet;

#[test]
fn only_an_explicit_unlimited_tfr_has_open_walls_above_cruise() {
    for ceiling in ["UNL", "unltd", "Unlimited"] {
        let ngb = json!({"tfr":{"temporaryFlightRestrictionList":[{
            "notamRecord":{"altitudeRange":{"minimum":1500,"maximum":ceiling,"qualifier":"AGL"}},
            "geometry":{"shape":[{"center":{"latitude":32.1,"longitude":-111.2},"radius":5}]}
        }]}});
        let items = parse_attention_items(&ngb, &NgbParseContext::default());
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.altitude_label.as_deref(), Some("1,500 ft AGL–UNL"));
        assert!(has_altitude_conflict(item, Some(85000)));
        let geojson = build_geojson(
            &items,
            &HashSet::from([BriefingFilterGroup::Tfr]),
            &HashSet::from([BriefingItemFilter::Tfr]),
            &HashSet::from([item.id.clone()]),
            &[],
            None,
        );
        let geo: Value = serde_json::from_str(&geojson).unwrap();
        let p = &geo["features"][0]["properties"];
        assert_eq!(p["source_lower_datum"], "agl");
        assert_eq!(p["source_upper_datum"], "unl");
        assert_eq!(p["selected"], true);
        assert!((p["lower_m"].as_f64().unwrap() - 457.2).abs() < 1e-8);
        assert!(p.get("upper_m").is_none());
    }
}

#[test]
fn unknown_and_inverted_limits_keep_the_lateral_only_display() {
    for bounds in [
        json!({"minimum":0}),
        json!({"maximum":400}),
        json!({"maximum":"UNL"}),
        json!({"minimum":2000,"maximum":1900}),
        json!({"minimum":0,"maximum":400,"qualifier":"UNKNOWN"}),
        json!({"minimum":0,"maximum":400,"qualifier":7}),
        json!({"minimum":-100,"maximum":400,"qualifier":"AGL"}),
        json!({"minimum":0,"maximum":"UNKNOWN"}),
        json!({"minimum":0,"maximum":"FL6000"}),
        json!({"minimum":"FL0-1","maximum":"FL600"}),
    ] {
        let ngb = json!({"tfr":{"temporaryFlightRestrictionList":[{"altitudeRange":bounds}]}});
        let items = parse_attention_items(&ngb, &NgbParseContext::default());
        assert_eq!(items.len(), 1);
        assert!(volume_for_item(&items[0]).is_none());
    }
}

#[test]
fn explicit_msl_feet_are_finite_even_at_a_flight_level_boundary() {
    let ngb = json!({"tfr":{"temporaryFlightRestrictionList":[{
        "altitudeRange":{"minimum":"SFC","maximum":60000,"qualifier":"MSL"}
    }]}});
    let items = parse_attention_items(&ngb, &NgbParseContext::default());
    assert_eq!(
        items[0].altitude_label.as_deref(),
        Some("SFC–60,000 ft MSL")
    );
    let volume = volume_for_item(&items[0]).unwrap();
    assert_eq!(volume.top_m, Some(18288.0));
    assert_eq!(volume.lower_reference, Ref::Sfc);
    assert_eq!(volume.upper_reference, Ref::Msl);
    assert!(!has_altitude_conflict(&items[0], Some(85000)));
}

#[test]
fn msl_zero_and_explicit_flight_levels_survive_the_range_default() {
    for (min, max, label, floor, ceiling) in [
        ("0", "FL600", "0 ft MSL–FL600", Ref::Msl, Ref::Fl),
        ("SFC", "FL600", "SFC–FL600", Ref::Sfc, Ref::Fl),
        ("FL050", "UNL", "FL050–UNL", Ref::Fl, Ref::Unl),
    ] {
        let ngb = json!({"tfr":{"temporaryFlightRestrictionList":[{
            "altitudeRange":{"minimum":min,"maximum":max,"qualifier":"MSL"}
        }]}});
        let items = parse_attention_items(&ngb, &NgbParseContext::default());
        assert_eq!(items[0].altitude_label.as_deref(), Some(label));
        let volume = volume_for_item(&items[0]).unwrap();
        assert_eq!(volume.lower_reference, floor);
        assert_eq!(volume.upper_reference, ceiling);
    }
}
