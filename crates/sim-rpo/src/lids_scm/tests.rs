use super::*;

#[test]
fn petal_profile_follows_the_cone_and_narrows_to_the_tip() {
    let p = PetalProfile::lids54();
    assert!((p.base_radius_m - 0.5225).abs() < 1e-12);
    assert!((p.cone_tan - 1.0).abs() < 1e-12);
    assert!(
        (p.radius_at(ASSUMED_PETAL_HEIGHT_M) - (0.5225 - ASSUMED_PETAL_HEIGHT_M)).abs() < 1e-12
    );
    assert!(p.tip_half_angle_rad < p.root_half_angle_rad);
    assert!((p.half_angle_at(0.0) - p.root_half_angle_rad).abs() < 1e-12);
    assert!((p.root_half_angle_rad.to_degrees() - 29.5).abs() < 1e-9);
}

#[test]
fn azimuth_layout_interleaves_petals_and_offsets_strikers() {
    let deg = |it: &mut dyn Iterator<Item = f64>| it.map(f64::to_degrees).collect::<Vec<_>>();
    let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
    assert!(close(
        &deg(&mut active_petal_azimuths_rad()),
        &[0.0, 120.0, 240.0]
    ));
    assert!(close(
        &deg(&mut scm_petal_azimuths_rad()),
        &[60.0, 180.0, 300.0]
    ));
    assert!(close(
        &deg(&mut striker_azimuths_rad()),
        &[41.0, 161.0, 281.0]
    ));
    assert_eq!(hook_azimuths_rad().count(), HOOK_COUNT);
    let mut jaws: Vec<f64> = jaw_azimuths_rad()
        .map(|a| scene_azimuth_rad(a).to_degrees().rem_euclid(360.0))
        .collect();
    jaws.sort_by(f64::total_cmp);
    assert!(close(&jaws, &[90.0, 210.0, 330.0]), "{jaws:?}");
}

#[test]
fn scm_ring_keeps_the_photographed_proportions() {
    let p = PetalProfile::lids54();
    let od = 2.0 * scm_ring_outer_radius_m();
    assert!((2.0 * p.bore_radius_m() / od - SCM_RING_ID_OVER_OD).abs() < 1e-12);
    assert!((scm_ring_thickness_m() / od - SCM_RING_THICKNESS_OVER_OD).abs() < 1e-12);
    assert!(scm_ring_outer_radius_m() < ASSUMED_HOOK_CIRCLE_RADIUS_M);
}

#[test]
fn hook_closes_onto_the_scm_ring_rear_face() {
    let open = hook_pose(0.0);
    let shut = hook_pose(1.0);
    assert!(open.jaw_inner_radius_m > scm_ring_outer_radius_m());
    assert!(shut.jaw_inner_radius_m < scm_ring_outer_radius_m());
    assert!((shut.jaw_bottom_m - scm_ring_thickness_m()).abs() < 1e-12);
    assert!((shut.pivot_radius_m - ASSUMED_HOOK_CIRCLE_RADIUS_M).abs() < 1e-12);
}

#[test]
fn hexapod_joints_match_the_stewart_layout() {
    for i in 0..ACTUATOR_COUNT {
        let (a0, r0, h0) = hexapod_base_joint(i);
        let (a1, r1) = hexapod_ring_joint(i);
        assert!((r0 - ASSUMED_LEG_BASE_RADIUS_M).abs() < 1e-12);
        assert!((r1 - ASSUMED_LEG_RING_RADIUS_M).abs() < 1e-12);
        assert!((h0 + ASSUMED_LEG_BASE_DEPTH_M).abs() < 1e-12);
        assert!((a1 - a0).abs().to_degrees() - 20.0 < 1e-9);
    }
}
