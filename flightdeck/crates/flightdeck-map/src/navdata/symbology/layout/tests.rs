use super::*;
use crate::navdata::simwpt::{FLAG_APT_HARD_SURFACE, FLAG_APT_TOWERED};

#[test]
fn spatial_invariance_prevents_dense_cluster_from_starving_sparse_region() {
    let mut recs = Vec::with_capacity(321);
    for i in 0..320 {
        let row = i / 20;
        let col = i % 20;
        recs.push(NavPointRecord {
            ident: format!("E{i:03}"),
            kind: NavPointKind::Airport,
            state: "NJ".to_owned(),
            name: format!("East {i}"),
            lat_deg: 36.0 + f64::from(row) * 0.45,
            lon_deg: -82.0 + f64::from(col) * 0.55,
            flags: FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
            aux0: 0xFFFF,
            aux1: 60,
        });
    }
    recs.push(NavPointRecord {
        ident: "ZZWS".to_owned(),
        kind: NavPointKind::Airport,
        state: "UT".to_owned(),
        name: "West Field".to_owned(),
        lat_deg: 41.0,
        lon_deg: -112.0,
        flags: FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
        aux0: 0xFFFF,
        aux1: 55,
    });

    let refs: Vec<&NavPointRecord> = recs.iter().collect();
    let db = flightbag_airports::builtin();
    let west_only = select_viewport_features(&[&recs[320]], 5.8, false, AeroChartStyle::Base, db);
    let full_conus = select_viewport_features(&refs, 5.8, false, AeroChartStyle::Base, db);
    assert!(west_only.iter().any(|f| f.ident == "ZZWS"));
    assert!(
        full_conus.iter().any(|f| f.ident == "ZZWS"),
        "dense East Coast cluster must not starve sparse western airport at same zoom"
    );
}

fn tier_classified(
    db: &AirportDatabase,
    ident: &str,
    flags: u32,
    longest_100ft: u16,
) -> ClassifiedNavFeature {
    let rec = NavPointRecord {
        ident: ident.to_owned(),
        kind: NavPointKind::Airport,
        state: "PA".to_owned(),
        name: ident.to_owned(),
        lat_deg: 40.6,
        lon_deg: -75.4,
        flags,
        aux0: 0xFFFF,
        aux1: longest_100ft,
    };
    classify_record(&rec, db, AeroChartStyle::Base)
}

#[test]
fn airport_tiers_and_priorities_follow_strict_hierarchy() {
    use crate::navdata::simwpt::{
        FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL, FLAG_APT_LONG_RWY_OVER_8069,
        FLAG_APT_MILITARY, FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
    };

    let db = flightbag_airports::builtin();
    let t1_flags =
        FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL | FLAG_APT_LONG_RWY_OVER_8069;
    let t2t_flags = FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL;
    let tier1 = tier_classified(db, "ZT1", t1_flags, 100);
    let tier2_twr = tier_classified(db, "ZT2T", t2t_flags, 38);
    let tier2_untwr = tier_classified(db, "ZT2U", FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL, 55);
    let tier3_local = tier_classified(db, "ZT3", FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_BEACON, 30);
    let tier4_turf = tier_classified(db, "ZT4", 0, 22);
    let tier4_priv = tier_classified(db, "ZPRV", FLAG_APT_PRIVATE, 20);
    let mil_gov_flags = FLAG_APT_PRIVATE
        | FLAG_APT_MILITARY
        | FLAG_APT_TOWERED
        | FLAG_APT_HARD_SURFACE
        | FLAG_APT_LONG_RWY_OVER_8069;
    let mil_gov = tier_classified(db, "ZMIL", mil_gov_flags, 113);
    let nasa_twr = tier_classified(
        db,
        "ZWAL",
        FLAG_APT_PRIVATE | FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_LONG_RWY_OVER_8069,
        88,
    );
    assert_eq!(tier1.tier, 1);
    assert_eq!(mil_gov.tier, 1);
    assert_eq!(nasa_twr.tier, 1);
    assert_eq!(tier2_twr.tier, 2);
    assert_eq!(tier2_untwr.tier, 2);
    assert_eq!(tier3_local.tier, 3);
    assert_eq!(tier4_turf.tier, 4);
    assert_eq!(tier4_priv.tier, 4);
    assert!(mil_gov.priority < tier4_priv.priority);
    assert!(nasa_twr.priority < tier4_priv.priority);
    assert!(tier1.priority < tier2_twr.priority);
    assert!(tier2_twr.priority < tier2_untwr.priority);
    assert!(tier2_untwr.priority < tier3_local.priority);
    assert!(tier3_local.priority < tier4_turf.priority);
    assert!(tier4_turf.priority < tier4_priv.priority);
}

#[test]
fn airport_selection_is_strictly_monotonic_across_zoom_bands() {
    use crate::navdata::simwpt::{
        FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_FUEL, FLAG_APT_LONG_RWY_OVER_8069,
        FLAG_APT_PRIVATE, FLAG_APT_TOWERED,
    };

    let db = flightbag_airports::builtin();
    let mut recs = Vec::new();
    let specs = [
        (
            "ZM01",
            FLAG_APT_TOWERED
                | FLAG_APT_HARD_SURFACE
                | FLAG_APT_HAS_FUEL
                | FLAG_APT_LONG_RWY_OVER_8069,
            110,
            NavPointKind::Airport,
        ),
        (
            "ZM02",
            FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_FUEL,
            58,
            NavPointKind::Airport,
        ),
        (
            "ZL03",
            FLAG_APT_HARD_SURFACE | FLAG_APT_HAS_BEACON,
            34,
            NavPointKind::Airport,
        ),
        ("ZN04", 0, 24, NavPointKind::Airport),
        ("ZPR5", FLAG_APT_PRIVATE, 20, NavPointKind::Airport),
        ("ZHL6", FLAG_APT_HARD_SURFACE, 2, NavPointKind::Heliport),
    ];
    for (i, (ident, flags, rwy, kind)) in specs.into_iter().enumerate() {
        for j in 0..8 {
            recs.push(NavPointRecord {
                ident: format!("{ident}{j}"),
                kind,
                state: "PA".to_owned(),
                name: format!("{ident}{j}"),
                lat_deg: 39.85 + (i as f64) * 0.008 + (j as f64) * 0.012,
                lon_deg: -75.40 + (i as f64) * 0.009 + (j as f64) * 0.011,
                flags,
                aux0: 0xFFFF,
                aux1: rwy,
            });
        }
    }
    let refs: Vec<&NavPointRecord> = recs.iter().collect();
    let mut prev_idents: HashSet<String> = HashSet::new();
    for z in [4.3, 5.8, 7.4, 9.0, 10.6, 12.2] {
        let kept = select_viewport_features(&refs, z, false, AeroChartStyle::Base, db);
        let cur_idents: HashSet<String> = kept
            .into_iter()
            .filter(|f| is_airport_bucket(f.kind))
            .map(|f| f.ident)
            .collect();
        for prev in &prev_idents {
            assert!(
                cur_idents.contains(prev),
                "airport {prev} selected at lower zoom disappeared at zoom {z}"
            );
        }
        prev_idents = cur_idents;
    }
    assert!(prev_idents.len() >= 12);
}

#[test]
fn colocated_vors_within_paved_airport_radius_are_flagged_white_dot() {
    let db = flightbag_airports::builtin();
    let (_, jfk) = db.by_code("KJFK").expect("KJFK built-in airport");
    let near_vor = NavPointRecord {
        ident: "JFK".to_owned(),
        kind: NavPointKind::VorDme,
        state: "NY".to_owned(),
        name: "KENNEDY".to_owned(),
        lat_deg: jfk.lat_deg + 0.004,
        lon_deg: jfk.lon_deg + 0.004,
        flags: 0,
        aux0: 15,
        aux1: 0,
    };
    let far_vor = NavPointRecord {
        ident: "DPK".to_owned(),
        kind: NavPointKind::VorDme,
        state: "NY".to_owned(),
        name: "DEER PARK".to_owned(),
        lat_deg: jfk.lat_deg + 0.08,
        lon_deg: jfk.lon_deg + 0.08,
        flags: 0,
        aux0: 15,
        aux1: 0,
    };
    let apt = NavPointRecord {
        ident: "KJFK".to_owned(),
        kind: NavPointKind::Airport,
        state: "NY".to_owned(),
        name: "JOHN F KENNEDY INTL".to_owned(),
        lat_deg: jfk.lat_deg,
        lon_deg: jfk.lon_deg,
        flags: FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
        aux0: 0xFFFF,
        aux1: 145,
    };
    let kept = select_viewport_features(
        &[&apt, &near_vor, &far_vor],
        10.0,
        true,
        AeroChartStyle::VfrPaper,
        db,
    );
    let jfk_vor = kept
        .iter()
        .find(|f| f.ident == "JFK")
        .expect("colocated JFK VOR");
    let dpk_vor = kept.iter().find(|f| f.ident == "DPK").expect("far DPK VOR");
    assert!(jfk_vor.colocated_vor);
    assert!(!dpk_vor.colocated_vor);
}

fn ifr_test_rec(
    ident: &str,
    kind: NavPointKind,
    flags: u32,
    aux1: u16,
    lat_deg: f64,
    lon_deg: f64,
) -> NavPointRecord {
    NavPointRecord {
        ident: ident.to_owned(),
        kind,
        state: "PA".to_owned(),
        name: ident.to_owned(),
        lat_deg,
        lon_deg,
        flags,
        aux0: 0xFFFF,
        aux1,
    }
}

#[test]
fn ifr_high_and_ifr_low_filters_enforce_iac_airport_and_vfr_waypoint_rules() {
    use crate::navdata::simwpt::{FLAG_APT_HARD_SURFACE, FLAG_APT_PRIVATE, FLAG_APT_TOWERED};

    let db = flightbag_airports::builtin();
    let long_paved = ifr_test_rec(
        "ZLNG",
        NavPointKind::Airport,
        FLAG_APT_TOWERED | FLAG_APT_HARD_SURFACE,
        55,
        40.10,
        -75.10,
    );
    let short_paved = ifr_test_rec(
        "ZSHT",
        NavPointKind::Airport,
        FLAG_APT_HARD_SURFACE,
        32,
        40.20,
        -75.20,
    );
    let long_turf = ifr_test_rec("ZTRF", NavPointKind::Airport, 0, 60, 40.30, -75.30);
    let heli = ifr_test_rec(
        "ZHEL",
        NavPointKind::Heliport,
        FLAG_APT_HARD_SURFACE,
        1,
        40.40,
        -75.40,
    );
    let vfr_wp = ifr_test_rec("VPTST", NavPointKind::VfrWaypoint, 0, 0, 40.50, -75.50);
    let priv_strip = ifr_test_rec(
        "ZPRV",
        NavPointKind::Airport,
        FLAG_APT_PRIVATE,
        25,
        40.60,
        -75.60,
    );
    let refs = vec![
        &long_paved,
        &short_paved,
        &long_turf,
        &heli,
        &vfr_wp,
        &priv_strip,
    ];

    let ifr_high = select_viewport_features(&refs, 10.5, true, AeroChartStyle::IfrHigh, db);
    let high_idents: Vec<&str> = ifr_high.iter().map(|f| f.ident.as_str()).collect();
    assert!(high_idents.contains(&"ZLNG"));
    for hidden in ["ZSHT", "ZTRF", "ZHEL", "VPTST", "ZPRV"] {
        assert!(
            !high_idents.contains(&hidden),
            "IFR High must hide {hidden}"
        );
    }

    let ifr_low = select_viewport_features(&refs, 10.5, true, AeroChartStyle::IfrLow, db);
    let low_idents: Vec<&str> = ifr_low.iter().map(|f| f.ident.as_str()).collect();
    assert!(low_idents.contains(&"ZLNG") && low_idents.contains(&"ZSHT"));
    for hidden in ["ZHEL", "VPTST", "ZPRV"] {
        assert!(!low_idents.contains(&hidden), "IFR Low must hide {hidden}");
    }

    let mut custom_filter = NavdataFilterStyle::for_chart_style(AeroChartStyle::IfrHigh);
    custom_filter.min_airport_runway_ft = 3_000;
    let overridden = select_viewport_features_with_filter(
        &refs,
        10.5,
        true,
        AeroChartStyle::IfrHigh,
        &custom_filter,
        db,
    );
    assert!(overridden.iter().any(|f| f.ident == "ZSHT"));
}
