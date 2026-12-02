//! The EFB's approach plate follows the active runway end of any database airport.

use std::{sync::Arc, time::Duration};

use sim_maplibre::{ApproachPlateOverlay, EfbDisplayMode, EfbPacer, EfbRefreshPolicy};
use web_time::Instant;

use super::{EfbStatus, PLATE_OPACITIES};

#[test]
fn georeferenced_plate_accepts_dtpp_and_external_overlays() {
    let plate = ApproachPlateOverlay::from_georef_corners(
        "kewr-ils-22l",
        "ILS OR LOC RWY 22L",
        "Flightbag d-TPP",
        [[-74.4, 40.8], [-74.0, 40.8], [-74.0, 40.5], [-74.4, 40.5]],
        Some(5.5),
        Arc::from(vec![1_u8, 2, 3]),
    )
    .expect("valid d-TPP plate");
    assert_eq!(plate.title, "ILS OR LOC RWY 22L");
    assert_eq!(plate.source_label, "Flightbag d-TPP");
    assert_eq!(plate.elevation_datum_m, Some(5.5));
}

#[test]
fn the_plate_opacity_cycle_starts_at_three_quarters() {
    assert_eq!(PLATE_OPACITIES, [0.75, 0.45, 0.95]);
    let status = EfbStatus {
        mode: sim_maplibre::EfbDisplayMode::CompactCorner,
        collapsed: false,
        zoom: sim_maplibre::DEFAULT_COMPACT_ZOOM,
        north_up: false,
        custom_bearing: false,
        free_pan: false,
        plate_shown: false,
        plate_opacity_pct: 75,
        diagram_shown: true,
        airport: "KEWR".to_owned(),
        plate_title: None,
        satellite: false,
    };
    assert!((status.zoom - 10.2).abs() < 1e-9);
}

#[test]
fn cockpit_and_standalone_pacers_avoid_vsync_storms_while_keeping_zero_lag_input() {
    let t0 = Instant::now();
    let mut pacer = EfbPacer::new(EfbRefreshPolicy::CockpitAdaptive);
    let compact = EfbDisplayMode::CompactCorner;
    let expanded = EfbDisplayMode::ExpandedEfb;

    assert!(pacer.should_render(t0, Duration::ZERO, compact, false, false, false));
    pacer.record_rendered(t0, Duration::ZERO);

    // Paused with network HTTP requests merely in flight (`has_ready_work == false`): 0 Hz.
    let t8 = t0 + Duration::from_millis(8);
    assert!(!pacer.should_render(t8, Duration::ZERO, compact, true, false, false));

    // Operator command (`dirty`) redraws immediately even 8 ms later.
    assert!(pacer.should_render(t8, Duration::ZERO, compact, true, true, false));

    // Flying at 120 Hz: compact inset coalesces motion and streaming arrivals to 66 ms (15 Hz).
    assert!(!pacer.should_render(t8, Duration::from_millis(8), compact, true, false, false));
    assert!(!pacer.should_render(t8, Duration::ZERO, compact, true, false, true));
    let t66 = t0 + Duration::from_millis(66);
    assert!(pacer.should_render(t66, Duration::ZERO, compact, true, false, true));

    // Expanded cockpit EFB draws arrived tiles immediately (0 ms) and paces motion at 33 ms.
    assert!(pacer.should_render(t8, Duration::ZERO, expanded, true, false, true));
    assert!(!pacer.should_render(t8, Duration::from_millis(8), expanded, true, false, false));
    let t33 = t0 + Duration::from_millis(33);
    assert!(pacer.should_render(t33, Duration::from_millis(33), expanded, true, false, false));

    // Standalone EFB draws arrived tiles immediately in any layout and rewinds cleanly.
    pacer.set_policy(EfbRefreshPolicy::StandaloneInteractive);
    pacer.record_rendered(t33, Duration::from_secs(10));
    assert!(pacer.should_render(
        t33 + Duration::from_millis(4),
        Duration::from_secs(10),
        compact,
        true,
        false,
        true
    ));
    assert!(pacer.should_render(
        t33 + Duration::from_millis(4),
        Duration::from_secs(2),
        compact,
        true,
        false,
        false
    ));
}

#[test]
fn synthetic_collapsed_status_reports_compact_collapsed_state_with_airport() {
    let status =
        super::cockpit::synthetic_collapsed_status(Some(&("KDOV".to_owned(), "01".to_owned())));
    assert_eq!(status.mode, EfbDisplayMode::CompactCorner);
    assert!(status.collapsed);
    assert_eq!(status.airport, "KDOV");

    let bare = super::cockpit::synthetic_collapsed_status(None);
    assert!(bare.collapsed);
    assert!(bare.airport.is_empty());
}
