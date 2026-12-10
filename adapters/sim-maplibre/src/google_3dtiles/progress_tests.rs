use super::{Google3dTilesManager, GoogleTilesConfig, SecretString};

#[test]
fn progress_tracks_connecting_streaming_ready_and_error_states() {
    let mut mgr = Google3dTilesManager::new();
    assert!(mgr.progress().is_none());

    mgr.set_config(Some(GoogleTilesConfig::byok(SecretString::new(
        "test-only-dummy-key",
    ))));
    let connecting = mgr.progress();
    assert!(connecting.is_some_and(|p| !p.ready && p.progress > 0.0 && p.progress < 0.25));

    mgr.seed_progress_test_state(24, 18, 6, None);
    let mid = mgr.progress();
    assert!(mid.is_some_and(|p| {
        !p.ready
            && p.drawn_tiles == 24
            && p.primary_pending == 18
            && p.foreground_pending == 6
            && p.progress > 0.5
            && p.progress < 1.0
    }));

    // Distant horizon tiles still pending (primary=12) while foreground_pending==0 marks ready.
    mgr.seed_progress_test_state(30, 12, 0, None);
    let done = mgr.progress();
    assert!(done.is_some_and(|p| p.ready && (p.progress - 1.0).abs() < 1e-6));

    mgr.seed_progress_test_state(0, 5, 5, Some("network error"));
    let err = mgr.progress();
    assert!(err.is_some_and(|p| p.ready && (p.progress - 1.0).abs() < 1e-6));

    mgr.set_config(None);
    assert!(mgr.progress().is_none());
}

#[test]
fn atomic_replace_holds_fine_urban_parent_until_all_children_ready() {
    use glam::DVec3;
    use sim_core::{CameraMount, SimInstant, VehicleState};
    use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};

    use super::{
        tileset::{BoundingObb, Refine},
        traversal::{TraversalCamera, TraversalNode, TraversalPick, select_tiles},
    };
    use crate::{conformal_stamp_from_vehicle, symmetric_frustum};

    let anchor = Geodetic::from_degrees(40.60, -74.04, 260.0);
    let ecef = geodetic_to_ecef(&anchor) + LocalFrame::at(&anchor).north() * 600.0;
    let vehicle = VehicleState::level_flight(&anchor, 0.0, 60.0);
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &CameraMount::forward_nose(DVec3::ZERO),
        DVec3::ZERO,
        symmetric_frustum(60.0_f64.to_radians(), 800, 600, 0.25, 300_000.0).unwrap(),
        0.0,
    )
    .unwrap();
    let cam = TraversalCamera::from_stamp(&stamp, [800, 600]);
    const CHILDREN: [usize; 2] = [1_usize, 2_usize];
    let make_node = |ge, ready, ch: &'static [usize]| TraversalNode {
        obb: BoundingObb::sphere(ecef, 80.0),
        geometric_error: ge,
        refine: Refine::Replace,
        has_content: true,
        content_ready: ready,
        children: ch,
    };

    // Parent has fine error (16 m <= 80 m): hold parent 0 until child 2 is ready too.
    let partial = [
        make_node(16.0, true, &CHILDREN),
        make_node(4.0, true, &[]),
        make_node(4.0, false, &[]),
    ];
    let mut picks = Vec::new();
    select_tiles(&partial, 0, &cam, 12.0, &mut picks);
    assert!(picks.contains(&TraversalPick::Draw(0)));
    assert!(!picks.contains(&TraversalPick::Draw(1)));
    assert!(
        picks
            .iter()
            .any(|p| matches!(p, TraversalPick::Fetch { idx: 2, .. }))
    );

    // Once both children are ready, swap atomically to [1, 2].
    let ready = [
        make_node(16.0, true, &CHILDREN),
        make_node(4.0, true, &[]),
        make_node(4.0, true, &[]),
    ];
    let mut picks_ready = Vec::new();
    select_tiles(&ready, 0, &cam, 12.0, &mut picks_ready);
    assert!(!picks_ready.contains(&TraversalPick::Draw(0)));
    assert!(picks_ready.contains(&TraversalPick::Draw(1)));
    assert!(picks_ready.contains(&TraversalPick::Draw(2)));
}

#[test]
fn throttle_enforces_token_budget_and_429_backoff() {
    use web_time::{Duration, Instant};

    use super::manager::throttle::FetchThrottle;

    let t0 = Instant::now();
    let mut throttle = FetchThrottle::new();
    // Drain initial burst cleanly (14 tokens).
    for _ in 0..14 {
        assert!(throttle.can_dispatch_at(t0));
        throttle.consume();
    }
    assert!(!throttle.can_dispatch_at(t0));

    // After 100ms at 90 req/s (~9 tokens refilled), dispatch opens again.
    let t1 = t0 + Duration::from_millis(100);
    assert!(throttle.can_dispatch_at(t1));

    // HTTP 429 cuts sustained rate in half and logs only once during cooldown.
    let r_before = throttle.rate_per_s();
    assert!(throttle.on_rate_limited_at(Some(3), t1));
    assert!(!throttle.on_rate_limited_at(Some(3), t1));
    let r_after_429 = throttle.rate_per_s();
    assert!(r_after_429 < r_before);
    assert!(throttle.is_cooling_down_at(t1 + Duration::from_secs(1)));
    assert!(!throttle.can_dispatch_at(t1 + Duration::from_secs(2)));
    assert!(throttle.can_dispatch_at(t1 + Duration::from_secs(4)));

    throttle.on_success();
    assert!(throttle.rate_per_s() > r_after_429);
}

#[test]
fn root_session_cache_reuses_within_window_and_rejects_mismatched_key() {
    use super::session_cache::{
        MAX_SESSION_AGE_SECS, auth_fingerprint, load_valid_at_path, save_at_path,
    };

    let dir =
        std::env::temp_dir().join(format!("simulate_3dtiles_sess_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("root_session.json");
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }

    let secret_a = "AIzaSy-TestSession-Alpha_999";
    let cfg_a = GoogleTilesConfig::byok(SecretString::new(secret_a));
    let cfg_b = GoogleTilesConfig::byok(SecretString::new("AIzaSy-TestSession-Beta_111"));
    assert_ne!(auth_fingerprint(&cfg_a), auth_fingerprint(&cfg_b));

    let payload = br#"{"asset":{"version":"1.0"},"root":{"geometricError":1000}}"#;
    save_at_path(&path, &cfg_a, payload, 1_700_000_000);

    let raw_disk = std::fs::read_to_string(&path).unwrap();
    assert!(!raw_disk.contains(secret_a));

    let hit = load_valid_at_path(&path, &cfg_a, 1_700_000_000 + 600);
    assert!(hit.is_some_and(|s| s.root_json == payload && s.age_secs == 600));

    // Wrong key or expired (< 3h boundary) must miss cleanly.
    assert!(load_valid_at_path(&path, &cfg_b, 1_700_000_600).is_none());
    assert!(load_valid_at_path(&path, &cfg_a, 1_700_000_000 + MAX_SESSION_AGE_SECS).is_none());

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn traversal_sse_is_invariant_to_retina_pixel_ratio() {
    use glam::DVec3;
    use sim_core::{CameraMount, SimInstant, VehicleState};
    use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};

    use super::{tileset::BoundingObb, traversal::TraversalCamera};
    use crate::{conformal_stamp_from_vehicle, symmetric_frustum};

    let anchor = Geodetic::from_degrees(40.70, -74.01, 300.0);
    let target = geodetic_to_ecef(&anchor) + LocalFrame::at(&anchor).north() * 1_000.0;
    let vehicle = VehicleState::level_flight(&anchor, 0.0, 60.0);
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &CameraMount::forward_nose(DVec3::ZERO),
        DVec3::ZERO,
        symmetric_frustum(45.0_f64.to_radians(), 1280, 720, 0.25, 300_000.0).unwrap(),
        0.0,
    )
    .unwrap();
    let cam_1x = TraversalCamera::from_stamp_scaled(&stamp, [1280, 720], 1.0);
    let cam_2x = TraversalCamera::from_stamp_scaled(&stamp, [2560, 1440], 2.0);
    let obb = BoundingObb::sphere(target, 50.0);
    assert!((cam_1x.sse_px(&obb, 16.0) - cam_2x.sse_px(&obb, 16.0)).abs() < 1e-6);
}
