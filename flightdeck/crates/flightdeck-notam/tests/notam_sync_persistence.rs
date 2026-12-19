//! Integration tests for `SyncPlanner`, `redb` `CacheStore` persistence, and offline time transitions.

use flightdeck_notam::{FAA_NMS, NotamCoordinator, SyncAction, SyncContext};
use flightdeck_store::CacheStore;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use world_core::{DecimalYear, GeodeticPosition};

const CAPE_XML: &str = include_str!("../../flightdeck-map/src/airspace/tfr/tests/cape.xml");
const CAPE_START: i64 = 1_797_670_140;
const CAPE_END: i64 = 1_797_682_560;

fn tfr_index(ids: &[&str]) -> String {
    let list: Vec<Value> = ids
        .iter()
        .map(|id| {
            json!({
                "notam_id": id,
                "facility": "ZMA",
                "type": "SPACE OPERATIONS",
                "mod_abs_time": "202612160158"
            })
        })
        .collect();
    Value::Array(list).to_string()
}

fn cape_nms_tfr_envelope(as_of: &str, updated: &str) -> String {
    json!({
        "as_of_utc": as_of,
        "cursor_utc": updated,
        "delta": false,
        "stale": false,
        "cache_age_s": 5,
        "source": "faa_nms",
        "sources": ["faa_nms"],
        "coverage": "complete",
        "upstream_status": "ok",
        "items": [{
            "nms_id": "NMS_ID_63491",
            "notam_id": "FDC 6/3491",
            "canonical_key": "fdc:6/3491",
            "sources": ["faa_nms"],
            "accountability": "ZMA",
            "location": "ZMA",
            "classification": "FDC",
            "keyword": "TFR",
            "severity": "warning",
            "effective_start_utc": "2026-12-19T08:49:00Z",
            "effective_end_utc": "2026-12-19T12:16:00Z",
            "schedule_text": "2612190849-2612191216",
            "cancelled": false,
            "lower_ft": 0,
            "lower_altitude_datum": "sfc",
            "upper_ft": 18000,
            "altitude_datum": "fl",
            "text": "AIRSPACE CAPE CANAVERAL LAUNCH OPERATIONS",
            "raw_text": "!FDC 6/3491 ZMA FL AIRSPACE CAPE CANAVERAL",
            "plain_text": "Cape Canaveral launch area.",
            "geometry": {
                "type": "Point",
                "coordinates": [-80.58, 28.6],
                "circle_m": 18520.0
            },
            "last_updated_utc": updated
        }],
        "tombstones": []
    })
    .to_string()
}

fn test_context(authenticated: bool) -> SyncContext {
    SyncContext {
        viewport_bbox: Some([40.0, -75.0, 41.0, -73.0]),
        zoom: 9.0,
        ownship: Some([40.68, -74.17]),
        route_waypoints: vec![[40.68, -74.17], [42.36, -71.00]],
        key_airports: vec!["KEWR".into(), "KBOS".into()],
        inspected_facility: Some("KJFK".into()),
        authenticated,
        online: true,
        tfr_enabled: true,
        notams_enabled: true,
        route_revision: 1,
    }
}

#[test]
fn planner_respects_auth_etag_backoff_and_redb_persistence_roundtrip() {
    let mut coord = NotamCoordinator::new();
    coord.update_context(test_context(false));
    assert!(matches!(
        coord.plan_sync(CAPE_START).as_slice(),
        [SyncAction::FetchGraphicTfrIndex]
    ));

    coord.update_context(test_context(true));
    let actions = coord.plan_sync(CAPE_START + 30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsLayers { .. }))
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsFacility { code, .. } if code == "KJFK"))
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsCorridor { .. }))
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsPoint { .. }))
    );

    coord
        .ingest_graphic_tfr_index(&tfr_index(&["6/3491"]), CAPE_START + 40)
        .unwrap();
    let mut details = BTreeMap::new();
    details.insert("6/3491".to_owned(), CAPE_XML.to_owned());
    coord.ingest_graphic_tfr_details(&details, CAPE_START + 45);
    coord
        .ingest_nms_json(
            FAA_NMS,
            "layers",
            &cape_nms_tfr_envelope("2026-12-19T08:50:00Z", "2026-12-19T08:50:00Z"),
            Some("W/\"g99\"".into()),
            CAPE_START + 50,
        )
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("Caches/flightdeck-cache.redb");
    let store = CacheStore::open(&db_path).unwrap();
    coord.flush_to_cache(&store).unwrap();
    drop(coord);
    drop(store);

    let reopened = CacheStore::open(&db_path).unwrap();
    let mut restored = NotamCoordinator::load_from_cache(&reopened, CAPE_START + 60).unwrap();
    assert_eq!(restored.status(CAPE_START + 60).tfr_count, 1);
    assert_eq!(restored.status(CAPE_START + 60).fused_count, 1);

    restored.update_context(test_context(true));
    let next_actions = restored.plan_sync(CAPE_START + 60 + 200);
    let layers_action = next_actions
        .iter()
        .find(|a| matches!(a, SyncAction::FetchNmsLayers { .. }));
    assert!(matches!(
        layers_action,
        Some(SyncAction::FetchNmsLayers {
            if_none_match: Some(etag),
            since_utc: Some(_),
            ..
        }) if etag == "W/\"g99\""
    ));
}

#[test]
fn offline_advance_time_transitions_scheduled_to_active_to_expired_without_network() {
    let mut coord = NotamCoordinator::new();
    coord
        .ingest_graphic_tfr_index(&tfr_index(&["6/3491"]), CAPE_START - 600)
        .unwrap();
    let mut details = BTreeMap::new();
    details.insert("6/3491".to_owned(), CAPE_XML.to_owned());
    coord.ingest_graphic_tfr_details(&details, CAPE_START - 600);

    let ksc = GeodeticPosition::wgs84(28.6, -80.58, 0.0);

    assert_eq!(coord.next_change_utc(CAPE_START - 10), Some(CAPE_START));
    assert_eq!(
        coord
            .world_notices(CAPE_START - 10)
            .tfrs_near(
                ksc,
                50_000.0,
                DecimalYear::from_unix_seconds(CAPE_START - 10)
            )
            .len(),
        0
    );

    let status = coord.advance_time(CAPE_START);
    assert_eq!(status.next_change_utc_s, Some(CAPE_END));
    assert_eq!(
        coord
            .world_notices(CAPE_START)
            .tfrs_near(ksc, 50_000.0, DecimalYear::from_unix_seconds(CAPE_START))
            .len(),
        1
    );

    coord.advance_time(CAPE_END);
    assert!(coord.tfr_overlay(CAPE_END).mapped_ids.is_empty());
    assert_eq!(
        coord
            .world_notices(CAPE_END)
            .tfrs_near(ksc, 50_000.0, DecimalYear::from_unix_seconds(CAPE_END))
            .len(),
        0
    );
}

#[test]
fn clear_source_backoff_unblocks_immediate_retry_after_signin() {
    let mut coord = NotamCoordinator::new();
    coord.update_context(test_context(true));
    for _ in 0..5 {
        coord.ingest_nms_error("faa_nms", "layers", 401, None, "unauthorized", CAPE_START);
    }
    let blocked = coord.plan_sync(CAPE_START + 5);
    assert!(
        !blocked
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsLayers { .. }))
    );

    coord.clear_source_backoff("faa_nms");
    let unblocked = coord.plan_sync(CAPE_START + 5);
    assert!(
        unblocked
            .iter()
            .any(|a| matches!(a, SyncAction::FetchNmsLayers { .. }))
    );
    let nms = coord
        .status(CAPE_START + 5)
        .sources
        .into_iter()
        .find(|s| s.source_id == "faa_nms")
        .unwrap();
    assert_eq!(nms.consecutive_errors, 0);
    assert!(nms.backoff_until_utc_s.is_none());
    assert!(nms.last_error.is_none());
}

#[test]
fn viewport_point_uses_viewport_center_when_panned_far_from_ownship() {
    let mut coord = NotamCoordinator::new();
    let mut ctx = test_context(true);
    ctx.ownship = Some([40.64, -73.78]); // JFK
    ctx.viewport_bbox = Some([46.0, 24.5, 49.0, 27.5]); // Europe (Romania/LRSV)
    coord.update_context(ctx);

    let actions = coord.plan_sync(CAPE_START);
    let point = actions
        .iter()
        .find_map(|a| match a {
            SyncAction::FetchNmsPoint { lat, lon, .. } => Some((*lat, *lon)),
            _ => None,
        })
        .expect("expected point sync action");
    assert!((point.0 - 47.5).abs() <= 0.5, "got lat {}", point.0);
    assert!((point.1 - 26.0).abs() <= 0.5, "got lon {}", point.1);
}
