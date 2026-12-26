use glam::{DMat4, DVec3};
use sim_core::{CockpitControls, FlapSelector};

use super::{ControlChannel, ControlJoint};

fn control_matrix(joints: &[ControlJoint], cockpit: &CockpitControls) -> DMat4 {
    let state = sim_core::AirframeArticulation {
        cockpit: *cockpit,
        ..Default::default()
    };
    super::control_matrix(joints, &state)
}

fn joint(channel: ControlChannel, origin: DVec3, axis: DVec3, per_unit: f64) -> ControlJoint {
    ControlJoint {
        channel,
        origin,
        axis,
        per_unit,
        rest: 0.0,
        slides: false,
    }
}

#[test]
fn every_authored_token_names_a_channel() {
    for (token, channel) in [
        ("pitch", ControlChannel::Pitch),
        ("roll", ControlChannel::Roll),
        ("yaw", ControlChannel::Yaw),
        ("magnetos", ControlChannel::Magnetos),
        ("ignition_master", ControlChannel::IgnitionMaster),
        ("throttle_right", ControlChannel::Throttle(1)),
        ("throttle_0", ControlChannel::Throttle(0)),
        ("throttle_1", ControlChannel::Throttle(1)),
        ("throttle_2", ControlChannel::Throttle(2)),
        ("throttle_3", ControlChannel::Throttle(3)),
        ("propeller_left", ControlChannel::Propeller(0)),
        ("propeller_2", ControlChannel::Propeller(2)),
        ("propeller_3", ControlChannel::Propeller(3)),
        ("mixture_right", ControlChannel::Mixture(1)),
        ("mixture_2", ControlChannel::Mixture(2)),
        ("mixture_3", ControlChannel::Mixture(3)),
        ("trim_elevator", ControlChannel::Trim(1)),
        ("trim_rudder", ControlChannel::Trim(2)),
        ("flap_selector", ControlChannel::FlapSelector),
        ("flap_selector_off_up", ControlChannel::FlapSelectorOffUp),
        ("gear_lever", ControlChannel::GearLever),
        ("gear_position", ControlChannel::GearPosition),
        ("flap_angle", ControlChannel::FlapAngle),
        ("latch_left", ControlChannel::HatchLatch(0)),
        ("latch_right", ControlChannel::HatchLatch(1)),
        ("glove_box", ControlChannel::GloveBox),
        ("map_light_aim", ControlChannel::MapLightAim),
        ("canopy_hatch", ControlChannel::CanopyHatch),
        ("window_left", ControlChannel::SideWindow(0)),
        ("window_right", ControlChannel::SideWindow(1)),
    ] {
        assert_eq!(ControlChannel::from_token(token), Some(channel), "{token}");
    }
    for unknown in [
        "",
        "throttle_centre",
        "throttle_4",
        "trim_flap",
        "gear",
        "pitch_left",
        "window_top",
        "window_2",
    ] {
        assert_eq!(ControlChannel::from_token(unknown), None, "{unknown}");
    }
}

#[test]
fn a_joint_at_rest_leaves_the_part_where_it_was_modelled() {
    let joints = [joint(
        ControlChannel::Throttle(0),
        DVec3::new(0.3, 0.7, 0.2),
        DVec3::X,
        1.0,
    )];
    let m = control_matrix(&joints, &CockpitControls::default());
    assert!(m.abs_diff_eq(DMat4::IDENTITY, 1e-12));
}

/// The wheel rolls about its own hub, and that hub rides the column as it pitches
/// about the pivot: the hub moves only with pitch, a rim point with both.
#[test]
fn the_wheel_rolls_about_a_hub_carried_by_the_pitching_column() {
    let pivot = DVec3::new(0.36, 0.86, -0.06);
    let hub = DVec3::new(0.0, 0.92, 0.42);
    let joints = [
        joint(ControlChannel::Pitch, pivot, DVec3::X, 0.2),
        joint(ControlChannel::Roll, hub, DVec3::Y, 1.0),
    ];
    let rolled = CockpitControls {
        roll_norm: 1.0,
        ..CockpitControls::default()
    };
    let m = control_matrix(&joints, &rolled);
    assert!(m.transform_point3(hub).abs_diff_eq(hub, 1e-12));
    let rim = hub + DVec3::new(0.19, 0.0, 0.0);
    let turned = m.transform_point3(rim);
    assert!((turned.distance(hub) - 0.19).abs() < 1e-12);
    assert!(
        (turned.y - hub.y).abs() < 1e-12,
        "roll stays in the wheel's plane"
    );

    let back = CockpitControls {
        pitch_norm: 1.0,
        roll_norm: 1.0,
        ..CockpitControls::default()
    };
    let m = control_matrix(&joints, &back);
    let hub_back = m.transform_point3(hub);
    assert!(
        hub_back.y < hub.y - 0.05,
        "pulling the column brings the hub aft"
    );
    assert!((hub_back.distance(pivot) - hub.distance(pivot)).abs() < 1e-12);
    let rim_back = m.transform_point3(rim);
    assert!((rim_back.distance(hub_back) - 0.19).abs() < 1e-12);
}

#[test]
fn sliding_pedals_and_detented_levers_follow_their_channels() {
    let pedal = ControlJoint {
        slides: true,
        ..joint(ControlChannel::Yaw, DVec3::ZERO, DVec3::Y, -0.08)
    };
    let right = CockpitControls {
        yaw_norm: 1.0,
        ..CockpitControls::default()
    };
    let moved = control_matrix(&[pedal], &right).transform_point3(DVec3::ZERO);
    assert!(moved.abs_diff_eq(DVec3::new(0.0, -0.08, 0.0), 1e-12));

    let lever = ControlJoint {
        rest: 1.0,
        ..joint(ControlChannel::FlapSelector, DVec3::ZERO, DVec3::X, -0.25)
    };
    let tip = DVec3::new(0.0, 0.0, 0.1);
    let at = |flap_selector| {
        let cockpit = CockpitControls {
            flap_selector,
            ..CockpitControls::default()
        };
        control_matrix(&[lever], &cockpit).transform_point3(tip)
    };
    assert!(at(FlapSelector::Closed).abs_diff_eq(tip, 1e-12));
    let (up, maneuver, down) = (
        at(FlapSelector::Up),
        at(FlapSelector::Maneuver),
        at(FlapSelector::Down),
    );
    assert!(up.y < 0.0 && maneuver.y > 0.0 && down.y > maneuver.y);
}

#[test]
fn map_light_swivels_on_its_clamp_between_the_stops() {
    let mount = DVec3::new(-0.30, 0.32, 0.47);
    let swivel = joint(
        ControlChannel::MapLightAim,
        mount,
        DVec3::X,
        -std::f64::consts::FRAC_PI_2,
    );
    for (command, expected) in [
        (-0.5, DVec3::Z),
        (0.5, (DVec3::Y + DVec3::Z).normalize()),
        (1.5, DVec3::Y),
    ] {
        let controls = CockpitControls {
            map_light_aim_norm: command,
            ..CockpitControls::default()
        };
        let matrix = control_matrix(&[swivel], &controls);
        assert!(matrix.transform_point3(mount).distance(mount) < 1e-9);
        assert!(matrix.transform_vector3(DVec3::Z).distance(expected) < 1e-9);
    }
}

#[test]
fn bow_handles_rotate_independently_around_their_pins() {
    let pin = DVec3::new(0.28, 0.31, 0.76);
    let test = |i| {
        joint(
            ControlChannel::HatchLatch(i),
            pin,
            DVec3::Y,
            std::f64::consts::PI,
        )
    };
    for (left, right, result) in [(-0.5, 1.5, -DVec3::Z), (0., 0.5, DVec3::X)] {
        let controls = CockpitControls {
            hatch_latch_norm: [left, right],
            ..CockpitControls::default()
        };
        let port = control_matrix(&[test(0)], &controls);
        assert!(port.transform_point3(DVec3::Z).distance(DVec3::Z) < 1e-9);
        let starboard = control_matrix(&[test(1)], &controls);
        assert!(starboard.transform_point3(pin).distance(pin) < 1e-9);
        assert!(starboard.transform_vector3(DVec3::Z).distance(result) < 1e-9);
    }
}

#[test]
fn position_discs_follow_actual_travel_independently_of_the_levers() {
    use crate::{PartSurface, SlotCameraRole, UsdAircraftAsset};
    use sim_core::AirframeArticulation;
    use std::f64::consts::FRAC_PI_2;

    let asset = UsdAircraftAsset::p38g().unwrap();
    let discs: Vec<_> = asset
        .parts()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.prim_path.ends_with("/rotor"))
        .collect();
    assert_eq!(discs.len(), 4);
    let mut state = AirframeArticulation::default();
    state.cockpit.gear_lever_down = true;
    state.cockpit.flap_selector = FlapSelector::Up;
    for f in [0., 0.25, 0.5, 0.75, 1., f64::NAN] {
        state.gear_pos_norm = f;
        state.flap_deg = (1. - f) * 40.;
        let draws = asset.evaluate_draws(&state, SlotCameraRole::PilotEye);
        for &(i, p) in &discs {
            let draw = draws.iter().find(|d| d.part_index == i).unwrap();
            assert!(matches!(p.surface, PartSurface::Display { .. }));
            let pin = p.control_joints[0].origin;
            let motion = p.rest_to_aircraft.inverse() * draw.part_to_aircraft;
            assert!(motion.transform_point3(pin).abs_diff_eq(pin, 1e-6));
            // Read the actual +U direction of the printing. It is the long
            // axis of the coloured symbol, opposite the OFF legend.
            let v = p
                .vertices
                .iter()
                .max_by(|a, b| a.uv[0].total_cmp(&b.uv[0]))
                .unwrap();
            let ray = motion.transform_vector3(DVec3::from_array(v.position.map(f64::from)) - pin);
            let bearing = (-ray.z).atan2(ray.x) - f64::from((v.uv[1] - 0.5).atan2(v.uv[0] - 0.5));
            let opposite = p.prim_path.contains("/Right/") || p.prim_path.contains("/Nose/");
            let turns = if f.is_nan() {
                if opposite { -0.5 } else { -1.5 }
            } else if p.prim_path.contains("/Flap/") {
                1. - f
            } else if opposite {
                2. - f
            } else {
                f
            };
            assert!(
                (bearing - turns * FRAC_PI_2).cos() > 0.999_999,
                "{} {bearing} {turns}",
                p.prim_path
            );
        }
    }
}

#[test]
fn the_two_b5_selectors_turn_towards_the_same_both_index() {
    use crate::usd_aircraft::{SlotCameraRole, UsdAircraftAsset};
    use sim_core::{AirframeArticulation, MagnetoSwitch};
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    let mut state = AirframeArticulation::default();
    for (switch, degrees) in [
        (MagnetoSwitch::Off, 0_f64),
        (MagnetoSwitch::Left, 30.),
        (MagnetoSwitch::Right, 60.),
        (MagnetoSwitch::Both, 90.),
        (MagnetoSwitch::Start, 90.),
    ] {
        state.cockpit.ignition = switch.into();
        let draws = asset.evaluate_draws(&state, SlotCameraRole::PilotEye);
        for (key, sign) in [("/MagnetoLeft", -1.), ("/MagnetoRight", 1.)] {
            let d = draws
                .iter()
                .find(|d| asset.parts()[d.part_index].prim_path.ends_with(key))
                .unwrap();
            let p = &asset.parts()[d.part_index];
            let mt = p.rest_to_aircraft.inverse() * d.part_to_aircraft;
            let pin = p.control_joints[0].origin;
            assert!(mt.transform_point3(pin).distance(pin) < 1e-6);
            let up = DVec3::new(0., 1., 0.0895).normalize();
            let (s, c) = (degrees * sign).to_radians().sin_cos();
            let index = mt.transform_vector3(up);
            assert!(
                index.distance(up * c - DVec3::X * s) < 1e-6,
                "{key} {switch:?} {index}"
            );
        }
    }
}

#[test]
fn four_engine_control_channels_and_prop_paths_resolve_independently() {
    let controls = CockpitControls {
        throttle_norm: [0.1, 0.2],
        throttle_extra: [0.3, 0.4],
        prop_norm: [0.5, 0.6],
        prop_extra: [0.7, 0.8],
        mixture_norm: [0.25, 0.5],
        mixture_extra: [0.75, 1.0],
        ..CockpitControls::default()
    };
    for i in 0..4 {
        assert!(
            (ControlChannel::Throttle(i).value(&controls) - (i as f64 + 1.0) * 0.1).abs() < 1e-9
        );
        assert!(
            (ControlChannel::Propeller(i).value(&controls) - (0.5 + i as f64 * 0.1)).abs() < 1e-9
        );
        assert!(
            (ControlChannel::Mixture(i).value(&controls) - (i as f64 + 1.0) * 0.25).abs() < 1e-9
        );
    }
    for (path, idx) in [
        ("/Wp3d/Prop1/Blade0", 0),
        ("/Wp3d/Prop2/Blade0", 1),
        ("/Wp3d/Prop3/Blade0", 2),
        ("/Wp3d/Prop4/Blade0", 3),
        ("/Wp3d/PropDisc1", 0),
        ("/Wp3d/PropDisc4", 3),
        ("/Generic/PropEngine2/Hub", 2),
        ("/P38g/PropRight/Blade0", 1),
        ("/P38g/PropDiscRight", 1),
        ("/C172/Powerplant/PropellerHub", 0),
    ] {
        assert_eq!(
            crate::usd_aircraft::joints::engine_index_for_path(path),
            idx,
            "{path}"
        );
    }
}

#[test]
fn lowered_lid_matches_export_and_holds_the_pin_fixed() {
    // Mount the two ends independently, including the station-dependent shift.
    let rake = -7.5_f64.atan2(51.);
    // cabin_stations.py installs the survey after mounting the lower fascia.
    let install = |local: DVec3| {
        let survey = local + DVec3::new(-0.003, 0.061716, 0.18779);
        let pitch = (-0.011987790836386809_f64).asin();
        glam::DQuat::from_rotation_x(pitch) * survey
            + DVec3::new(0., -0.00017174270729476332, -0.015558215084234528)
    };
    let mount = |x: f64| {
        let fraction = (x - 0.28) / 0.18;
        let shift =
            (DVec3::new(0.37, 5.95, -0.42) + fraction * DVec3::new(19.19, 5., 0.48)) * 0.001;
        let offset = DVec3::new(x, 0.5845 - 0.595, -0.1058 + 0.066) + shift;
        install(DVec3::new(0., 0.610, -0.066) + glam::DQuat::from_rotation_x(rake) * offset)
    };
    let ends = [mount(0.3035), mount(0.4455)];
    let [a, b] = ends;
    let axis = (b - a).normalize();
    let pin = (a + b) * 0.5;
    let travel = 98_f64.to_radians() + 0.087;
    let lid = joint(ControlChannel::GloveBox, pin, axis, travel);
    let edge = install(DVec3::new(
        0.38494475,
        0.6186749485947706,
        -0.03618138712573276,
    ));
    for fraction in [0., 0.25, 0.5, 0.75, 1., 0.] {
        let cockpit = CockpitControls {
            glove_box_norm: fraction,
            ..Default::default()
        };
        let m = control_matrix(&[lid], &cockpit);
        let exported = super::lid_matrix(&sim_core::AirframeArticulation {
            cockpit,
            ..Default::default()
        });
        assert!(m.abs_diff_eq(exported, 1e-12));
        for end in ends {
            assert!(m.transform_point3(end).abs_diff_eq(end, 1e-12));
        }
        let turn = glam::DQuat::from_axis_angle(axis, fraction * travel);
        assert!(
            m.transform_point3(edge)
                .abs_diff_eq(pin + turn * (edge - pin), 1e-12)
        );
    }
}
