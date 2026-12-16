//! Integration tests for `BriefingMapRunwayClosure` parsing, daily UTC windows, and segment geometry.

use flightdeck_briefing::{
    BriefingAttentionItem, BriefingHazardCategory, BriefingMapRunwayClosure, BriefingRunwaySegment,
    BriefingSeverity, MapClosureExtent, same_runway_end,
};

fn rwy_item(
    encoded: &str,
    plain: &str,
    keyword: Option<&str>,
    cat: BriefingHazardCategory,
) -> BriefingAttentionItem {
    BriefingAttentionItem {
        id: encoded.to_owned(),
        category: cat,
        severity: BriefingSeverity::Warning,
        code: "KSMQ".to_owned(),
        title: String::new(),
        summary: String::new(),
        encoded_text: encoded.to_owned(),
        plain_text: plain.to_owned(),
        flight_category: None,
        latitude_deg: None,
        longitude_deg: None,
        geometry: None,
        altitude_label: None,
        notam_keyword: keyword.map(str::to_owned),
        sections: Vec::new(),
        altitude: None,
        passing: None,
        effective: None,
    }
}

#[test]
fn parses_whole_partial_and_spaced_runway_closures() {
    let whole = BriefingMapRunwayClosure::parse(&rwy_item(
        "!TEB 12/054 KTEB RWY 06/24 CLSD 202612161100-202612161700",
        "",
        Some("RWY"),
        BriefingHazardCategory::Notam,
    ));
    assert_eq!(whole.as_ref().map(|c| c.end_a.as_str()), Some("06"));
    assert_eq!(whole.as_ref().map(|c| c.end_b.as_str()), Some("24"));
    assert_eq!(
        whole.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::Whole)
    );

    let partial = BriefingMapRunwayClosure::parse(&rwy_item(
        "!SMQ 03/006 KSMQ RWY 17/35 N 650FT CLSD 202503301841-PERM",
        "",
        Some("RWY"),
        BriefingHazardCategory::Notam,
    ));
    assert_eq!(
        partial.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::Partial {
            side: "N".to_owned(),
            length_ft: 650,
        })
    );

    let spaced = BriefingMapRunwayClosure::parse(&rwy_item(
        "!SMQ 03/006 KSMQ RWY 17/35 N 650 FT CLSD 202503301841-PERM EST",
        "",
        Some("RWY"),
        BriefingHazardCategory::Notam,
    ));
    assert_eq!(
        spaced.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::Partial {
            side: "N".to_owned(),
            length_ft: 650,
        })
    );
}

#[test]
fn parses_daily_partial_daily_exclusions_and_plain_fallback() {
    let daily = BriefingMapRunwayClosure::parse(&rwy_item(
        "!MIV 12/119 N40 RWY 07/25 CLSD DLY 1200-2000 202612151200-202612182000",
        "",
        Some("RWY"),
        BriefingHazardCategory::Notam,
    ));
    assert_eq!(
        daily.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::Daily {
            start_minute: 720,
            end_minute: 1200,
        })
    );

    let both = BriefingMapRunwayClosure::parse(&rwy_item(
        "!TEB 12/060 KTEB RWY 06/24 SW 1500FT CLSD DLY 0300-0900 2612150300-2612200900",
        "",
        Some("RWY"),
        BriefingHazardCategory::Notam,
    ));
    assert_eq!(
        both.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::PartialDaily {
            side: "SW".to_owned(),
            length_ft: 1500,
            start_minute: 180,
            end_minute: 540,
        })
    );

    assert!(
        BriefingMapRunwayClosure::parse(&rwy_item(
            "!MIV 12/097 N40 RWY 07/25 CLSD TO XNG 202612110023-202703311800",
            "",
            Some("RWY"),
            BriefingHazardCategory::Notam,
        ))
        .is_none()
    );

    let plain_ddntm = BriefingMapRunwayClosure::parse(&rwy_item(
        "illegible",
        "RWY 17/35 N 650FT CLSD",
        None,
        BriefingHazardCategory::ClosedUnsafeNotam,
    ));
    assert_eq!(
        plain_ddntm.as_ref().map(|c| &c.extent),
        Some(&MapClosureExtent::Partial {
            side: "N".to_owned(),
            length_ft: 650,
        })
    );

    assert!(same_runway_end("06", "6"));
    assert!(same_runway_end("24L", "24L"));
    assert!(!same_runway_end("6L", "6R"));
}

#[test]
fn daily_window_and_partial_line_placement_match_geometry() {
    let seg = BriefingRunwaySegment {
        end_a: "6".to_owned(),
        end_b: "24".to_owned(),
        lon_a: -74.06,
        lat_a: 40.85,
        lon_b: -74.05,
        lat_b: 40.86,
        length_m: 1500.0,
    };
    let closure = BriefingMapRunwayClosure {
        item_id: "x".to_owned(),
        airport: "KTEB".to_owned(),
        end_a: "06".to_owned(),
        end_b: "24".to_owned(),
        extent: MapClosureExtent::Partial {
            side: "N".to_owned(),
            length_ft: 750,
        },
    };
    assert_eq!(
        closure
            .matching_segment(std::slice::from_ref(&seg))
            .map(|s| &s.end_b),
        Some(&"24".to_owned())
    );
    let line = closure.line_on(&seg, 0.0);
    assert!(!line.mark_ends);
    assert!((line.lat_a - 40.86).abs() < 1e-6);
    assert!(line.lat_b < line.lat_a && line.lat_b > 40.85);

    let daily = BriefingMapRunwayClosure {
        item_id: "d".to_owned(),
        airport: "N40".to_owned(),
        end_a: "07".to_owned(),
        end_b: "25".to_owned(),
        extent: MapClosureExtent::Daily {
            start_minute: 720,
            end_minute: 1200,
        },
    };
    assert!(daily.is_closed_at_unix(1_797_429_600.0));
    let scheduled_line = daily.line_on(&seg, 1_797_454_800.0);
    assert!(!scheduled_line.mark_ends);
    assert!(scheduled_line.scheduled);
}
