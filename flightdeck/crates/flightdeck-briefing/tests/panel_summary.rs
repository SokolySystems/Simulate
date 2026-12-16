//! Integration tests for `BriefingPanelSummary` counts, grouping, and freshness/route states.

use flightdeck_briefing::{
    BriefingAttentionItem, BriefingHazardCategory, BriefingItemFilter, BriefingKind,
    BriefingSeverity, PanelGroupKind, PanelSummaryState, build_panel_summary,
    panel_group_id_for_airport,
};
use std::collections::HashSet;

const FETCHED_UNIX: f64 = 1_797_238_000.0;

fn summary_item(
    id: &str,
    code: &str,
    severity: BriefingSeverity,
    category: BriefingHazardCategory,
    keyword: Option<&str>,
    sections: &[&str],
) -> BriefingAttentionItem {
    BriefingAttentionItem {
        id: id.to_owned(),
        category,
        severity,
        code: code.to_owned(),
        title: format!("{code} {id}"),
        summary: String::new(),
        encoded_text: String::new(),
        plain_text: String::new(),
        flight_category: None,
        latitude_deg: Some(40.7),
        longitude_deg: Some(-74.2),
        geometry: None,
        altitude_label: None,
        notam_keyword: keyword.map(str::to_owned),
        sections: sections.iter().map(|s| (*s).to_owned()).collect(),
        altitude: None,
        passing: None,
        effective: None,
    }
}

fn unlocated(mut item: BriefingAttentionItem) -> BriefingAttentionItem {
    item.latitude_deg = None;
    item.longitude_deg = None;
    item
}

fn with_flight_cat(mut item: BriefingAttentionItem, cat: &str) -> BriefingAttentionItem {
    item.flight_category = Some(cat.to_owned());
    item
}

fn all_filters() -> HashSet<BriefingItemFilter> {
    [
        BriefingItemFilter::Closed,
        BriefingItemFilter::Tfr,
        BriefingItemFilter::Areas,
        BriefingItemFilter::Airport,
        BriefingItemFilter::Obstacles,
        BriefingItemFilter::Weather,
    ]
    .into_iter()
    .collect()
}

fn route_kind() -> BriefingKind {
    BriefingKind::Route {
        departure: "KEWR".to_owned(),
        destination: "N51".to_owned(),
        route_string: "DCT".to_owned(),
        corridor_width_nm: 25,
    }
}

fn sample_dep_items() -> Vec<BriefingAttentionItem> {
    let ntm = BriefingHazardCategory::Notam;
    let closed = BriefingHazardCategory::ClosedUnsafeNotam;
    vec![
        summary_item(
            "1",
            "KEWR",
            BriefingSeverity::Warning,
            closed,
            Some("RWY"),
            &["ddntm", "ntmdep"],
        ),
        summary_item(
            "2",
            "EWR",
            BriefingSeverity::Caution,
            ntm,
            Some("RWY"),
            &["ntmdep"],
        ),
        summary_item(
            "3",
            "EWR",
            BriefingSeverity::Advisory,
            ntm,
            Some("TWY"),
            &["ntmdep"],
        ),
        summary_item(
            "4",
            "EWR",
            BriefingSeverity::Advisory,
            ntm,
            Some("OBST"),
            &["ntmdep"],
        ),
        summary_item(
            "5",
            "EWR",
            BriefingSeverity::Advisory,
            ntm,
            Some("OBST"),
            &["ntmdep"],
        ),
    ]
}

fn sample_summary_items() -> Vec<BriefingAttentionItem> {
    let ntm = BriefingHazardCategory::Notam;
    let met = BriefingHazardCategory::Metar;
    let mut items = sample_dep_items();
    items.extend([
        summary_item(
            "6",
            "N51",
            BriefingSeverity::Advisory,
            ntm,
            Some("RWY"),
            &["ntmdest"],
        ),
        summary_item(
            "7",
            "TEB",
            BriefingSeverity::Caution,
            ntm,
            Some("AIRSPACE"),
            &[],
        ),
        summary_item(
            "8",
            "MMU",
            BriefingSeverity::Advisory,
            ntm,
            Some("RWY"),
            &[],
        ),
        unlocated(summary_item(
            "9",
            "FDC",
            BriefingSeverity::Info,
            ntm,
            None,
            &[],
        )),
        with_flight_cat(
            summary_item("m1", "KEWR", BriefingSeverity::Advisory, met, None, &[]),
            "VFR",
        ),
        with_flight_cat(
            summary_item("m2", "N51", BriefingSeverity::Caution, met, None, &[]),
            "MVFR",
        ),
    ]);
    items
}

#[test]
fn counts_grouping_and_states_match_briefing_summary_contract() {
    let summary = build_panel_summary(
        &route_kind(),
        FETCHED_UNIX,
        FETCHED_UNIX + 60.0,
        Some(("KEWR", "N51")),
        &sample_summary_items(),
        &all_filters(),
    );
    assert_eq!(summary.state, PanelSummaryState::Normal);
    assert_eq!(summary.title, "KEWR\u{2192}N51");
    assert_eq!(summary.warning_count, 1);
    assert_eq!(summary.caution_count, 3);
    assert_eq!(summary.closed_unsafe_count, 1);
    assert_eq!(summary.closure_line.as_deref(), Some("1 closed / unsafe"));
    assert_eq!(summary.departure_category.as_deref(), Some("VFR"));
    assert_eq!(summary.destination_category.as_deref(), Some("MVFR"));

    let kinds: Vec<PanelGroupKind> = summary.groups.iter().map(|g| g.kind).collect();
    assert_eq!(
        kinds,
        vec![
            PanelGroupKind::Departure,
            PanelGroupKind::Enroute,
            PanelGroupKind::Enroute,
            PanelGroupKind::Destination,
            PanelGroupKind::Other,
        ]
    );
    if let Some(dep) = summary.groups.first() {
        let att_ids: Vec<&str> = dep.attention.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(att_ids, vec!["1", "2"]);
        assert_eq!(dep.other.len(), 4);
        assert_eq!(
            dep.other_breakdown,
            "OBST 2 \u{00b7} METAR 1 \u{00b7} TWY 1"
        );
    }
    assert_eq!(summary.groups.get(1).map(|g| g.id.as_str()), Some("TEB"));
    assert_eq!(summary.groups.get(2).map(|g| g.id.as_str()), Some("MMU"));
    let ids: Vec<String> = summary.groups.iter().map(|g| g.id.clone()).collect();
    assert_eq!(
        panel_group_id_for_airport(
            "EWR",
            summary.departure_airport.as_deref(),
            summary.destination_airport.as_deref(),
            &ids
        )
        .as_deref(),
        Some("dep")
    );
    assert_eq!(
        panel_group_id_for_airport(
            "KTEB",
            summary.departure_airport.as_deref(),
            summary.destination_airport.as_deref(),
            &ids
        )
        .as_deref(),
        Some("TEB")
    );
}

#[test]
fn stale_route_changed_and_outside_ddntm_runway_closure_states() {
    let mut partial = unlocated(summary_item(
        "!EWR 12/100",
        "EWR",
        BriefingSeverity::Warning,
        BriefingHazardCategory::Notam,
        Some("RWY"),
        &["ntmdep"],
    ));
    partial.encoded_text =
        "!EWR 12/100 EWR RWY 04L/22R N 1000FT CLSD 2612140100-2612141000".to_owned();
    let mut elsewhere = unlocated(summary_item(
        "!TEB 12/001",
        "TEB",
        BriefingSeverity::Advisory,
        BriefingHazardCategory::Notam,
        Some("RWY"),
        &[],
    ));
    elsewhere.encoded_text = "!TEB 12/001 TEB RWY 06/24 CLSD 2612140100-2612141000".to_owned();

    let with_rwy = build_panel_summary(
        &route_kind(),
        FETCHED_UNIX,
        FETCHED_UNIX,
        Some(("KEWR", "N51")),
        &[partial, elsewhere.clone()],
        &all_filters(),
    );
    assert_eq!(with_rwy.runway_closure_count, 1);
    assert_eq!(
        with_rwy.closure_line.as_deref(),
        Some("1 runway closure at departure / destination")
    );

    let clean = build_panel_summary(
        &route_kind(),
        FETCHED_UNIX,
        FETCHED_UNIX,
        Some(("KEWR", "N51")),
        std::slice::from_ref(&elsewhere),
        &all_filters(),
    );
    assert_eq!(
        clean.closure_line.as_deref(),
        Some("No closures at departure or destination (Flight Service)")
    );

    let stale = build_panel_summary(
        &route_kind(),
        FETCHED_UNIX,
        FETCHED_UNIX + 61.0 * 60.0,
        Some(("KEWR", "N51")),
        std::slice::from_ref(&elsewhere),
        &all_filters(),
    );
    assert_eq!(stale.state, PanelSummaryState::Stale { minutes: 61 });
    assert_eq!(stale.closure_line, None);

    let moved = build_panel_summary(
        &route_kind(),
        FETCHED_UNIX,
        FETCHED_UNIX,
        Some(("KEWR", "KTEB")),
        &[elsewhere],
        &all_filters(),
    );
    assert_eq!(moved.state, PanelSummaryState::RouteChanged);
    assert_eq!(moved.closure_line, None);
}
