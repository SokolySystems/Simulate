//! Check the installed cockpit surfaces and drawn vertices in the model frame.
use crate::{SlotCameraRole, UsdAircraftAsset, UsdMeshPart};
use glam::{DMat4, DVec3};
use sim_core::{AirframeArticulation, PropellerShaft};

// Count installations by path. The nose and starboard discs use the
// same drawing, and one missing print can otherwise mask a duplicate.
pub(super) fn display_paths() -> std::collections::BTreeSet<String> {
    let pack = sim_p38g::p38g_instrument_pack().unwrap();
    let instruments = pack
        .layout
        .iter()
        .map(|entry| format!("Instruments/{}/{}", entry.slot, entry.instrument));
    let placards = sim_p38g::p38g_placards()
        .into_iter()
        .map(|plate| format!("Placards/{}", plate.name));
    let fixed = [
        "Instruments/flap_and_gear_position/empty",
        "Instruments/carburetor_air_temperature/empty",
        "Instruments/dual_indicator_right/empty",
        "Instruments/dual_indicator_lower/empty",
        "Instruments/ammeter/empty",
        "InstrumentPanel/Position/Left/port_wheel_disc/rotor",
        "InstrumentPanel/Position/Right/wheel_disc/rotor",
        "InstrumentPanel/Position/Nose/wheel_disc/rotor",
        "InstrumentPanel/Position/Flap/flap_disc/rotor",
        "Oxygen/oxygen_pressure/empty",
        "Pedestal/rudder_trim/print",
        "Pedestal/flow_a1/print",
        "Pedestal/primer_handle/print",
        "Pedestal/primer_index/print",
        "Pedestal/oxygen_regulator/print",
        "SwitchBoxes/ignition_b5/print",
        "SwitchBoxes/dc_volts/print",
        "SwitchBoxes/dc_amps/print",
        "SwitchBoxes/light_switches/print",
        "SwitchBoxes/oil_dilution/print",
    ];
    instruments
        .chain(placards)
        .chain(fixed.map(String::from))
        .map(|suffix| format!("/P38g/CockpitInterior/{suffix}"))
        .collect()
}

fn pose<'a>(
    asset: &'a UsdAircraftAsset,
    art: &AirframeArticulation,
    path: &str,
) -> (&'a UsdMeshPart, DMat4) {
    asset
        .evaluate_draws(art, SlotCameraRole::External)
        .into_iter()
        .find_map(|d| {
            let p = asset.parts().get(d.part_index)?;
            (p.prim_path == path).then_some((p, d.part_to_aircraft))
        })
        .unwrap_or_else(|| panic!("No draw for {path}"))
}

#[test]
fn six_pitch_shafts_hold_station_through_spin_and_feather() {
    use sim_p38g::{BOOM_X, PROP_BLADE_OFFSET_M, PROP_HUB_Y, PROP_HUB_Z, PROP_RADIUS_M};
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    for (left, right) in [(16.8, 87.0), (34.0, 51.8), (87.0, 16.8)] {
        let art = AirframeArticulation {
            propeller_phase_rad: -0.76,
            propeller_sense: -1.0,
            propeller_blade_angle_deg: left,
            propeller_right: PropellerShaft {
                rpm: 0.0,
                phase_rad: 1.22,
                sense: 1.0,
                blade_angle_deg: right,
            },
            ..Default::default()
        };
        for (side, sign, angle, phase) in [("Left", -1.0, left, -0.76), ("Right", 1.0, right, 1.22)]
        {
            let hub = DVec3::new(
                sign * f64::from(BOOM_X),
                f64::from(PROP_HUB_Y + PROP_BLADE_OFFSET_M),
                f64::from(PROP_HUB_Z),
            );
            for i in 0..3 {
                let path = format!("/P38g/Prop{side}/Blade{i}");
                let (blade, m) = pose(&asset, &art, &path);
                let (_, tip) = pose(&asset, &art, &format!("/P38g/Prop{side}/BladeTip{i}"));
                assert_eq!(m, tip);
                let spin = phase + f64::from(i) * std::f64::consts::TAU / 3.0;
                let radial = DMat4::from_rotation_y(spin).transform_vector3(DVec3::X);
                assert!(m.transform_point3(DVec3::ZERO).distance(hub) < 1e-6);
                assert!(m.transform_vector3(DVec3::X).distance(radial) < 1e-6);
                let tangent = sign * DVec3::Y.cross(radial);
                let mut section = blade
                    .vertices
                    .iter()
                    .map(|v| glam::Vec3::from(v.position).as_dvec3())
                    .filter(|p| (p.x - 0.75 * f64::from(PROP_RADIUS_M)).abs() < 1e-5);
                let chord = m.transform_vector3(section.next().unwrap() - section.nth(23).unwrap());
                let beta = chord.y.atan2(chord.dot(tangent)).to_degrees();
                assert!((beta - angle).abs() < 0.01, "{path} {beta} vs {angle}");
            }
        }
    }
}

#[test]
fn single_engine_blur_is_on_the_spinning_side() {
    let aircraft = UsdAircraftAsset::p38g_shared().unwrap();
    let art = AirframeArticulation {
        propeller_feathered: [true, false],
        propeller_blade_angle_deg: 87.0,
        propeller_right: PropellerShaft {
            phase_rad: 0.5,
            rpm: 1400.0,
            sense: 1.0,
            blade_angle_deg: 37.0,
        },
        ..Default::default()
    };
    let draws = aircraft.evaluate_draws(&art, SlotCameraRole::External);
    let mut discs = draws.iter().filter(|d| d.is_prop_disc);
    let d = discs.next().unwrap();
    assert_eq!(
        aircraft.parts()[d.part_index].prim_path,
        "/P38g/PropDiscRight"
    );
    assert!(discs.next().is_none());
    assert!((d.prop_phase_rad + 0.5 - std::f32::consts::TAU).abs() < 1e-5);
    assert!((d.blade_pitch_rad.to_degrees() - 37.0).abs() < 0.001);
}

#[test]
fn tabs_ride_their_own_parent_and_turn_on_the_separate_hinge() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    let mut art = AirframeArticulation {
        left_aileron_rad: 0.19,
        right_aileron_rad: -0.31,
        elevator_rad: 0.26,
        rudder_rad: 0.32,
        ..Default::default()
    };
    for (parent, tab) in [
        ("Wing/AileronLeft", "Wing/AileronTrimTabLeft"),
        ("Wing/AileronRight", "Wing/AileronTrimTabRight"),
        ("Empennage/Elevator", "Empennage/ElevatorTrimTab"),
        ("Empennage/RudderRight", "Empennage/RudderRightTrimTab"),
        ("Empennage/RudderLeft", "Empennage/RudderLeftTrimTab"),
    ] {
        let name = format!("/P38g/{parent}");
        let tab = format!("/P38g/{tab}");
        art.trim_tab_rad = [0.0; 3];
        let (p, m) = pose(&asset, &art, &name);
        let (t, n) = pose(&asset, &art, &tab);
        assert!(m.abs_diff_eq(n, 1e-7));
        let axis = p.custom_hinge_axis.unwrap();
        assert!(
            m.transform_point3(axis)
                .distance(p.rest_to_aircraft.transform_point3(axis))
                < 1e-6
        );
        if parent.contains("Aileron") {
            let z = m.transform_vector3(-DVec3::Y).z;
            assert!(if parent.ends_with("Left") {
                z < -0.15
            } else {
                z > 0.25
            });
        }
        art.trim_tab_rad = [0.14; 3];
        let (_, moved) = pose(&asset, &art, &tab);
        let j = t.control_joints.first().unwrap();
        for point in [j.origin, j.origin + j.axis] {
            assert!(
                moved
                    .transform_point3(point)
                    .distance(n.transform_point3(point))
                    < 1e-6
            );
        }
        let aft = j.origin - 0.1 * DVec3::Y;
        assert!(
            moved
                .transform_point3(aft)
                .distance(n.transform_point3(aft))
                > 0.012
        );
    }
}

#[test]
fn each_gear_member_is_tagged_for_retraction() {
    use crate::PartRole;
    let p38 = UsdAircraftAsset::p38g_shared().unwrap();
    for leg in ["Nose", "MainLeft", "MainRight"] {
        for piece in [
            "Strut",
            "Truck",
            "Piston",
            "UpperLink",
            "LowerLink",
            "DragBarrel",
            "DragRod",
        ] {
            let path = format!("/P38g/Gear/{leg}{piece}");
            assert!(
                p38.parts()
                    .iter()
                    .any(|p| p.prim_path == path && p.role == PartRole::GearStruts),
                "{path}"
            );
        }
    }
}

#[test]
fn elevator_panels_leave_space_for_both_rudders() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    for angle in [-0.32, 0.0, 0.32] {
        let state = AirframeArticulation {
            rudder_rad: angle,
            ..Default::default()
        };
        for side in ["Left", "Right"] {
            let (_, rudder) = pose(&asset, &state, &format!("/P38g/Empennage/Rudder{side}"));
            for name in ["Elevator", "ElevatorUnderside"] {
                let (part, m) = pose(&asset, &state, &format!("/P38g/Empennage/{name}"));
                let local = rudder.inverse() * m;
                for v in &part.vertices {
                    let p = local.transform_point3(glam::Vec3::from(v.position).as_dvec3());
                    if p.y < 0.0 {
                        assert!(p.x.abs() > 0.043, "{side} at {angle} rad: {p:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn fowler_rollers_follow_the_hinge_without_pitching_with_the_flap() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    for flap_deg in [0.0, 8.0, 20.0, 40.0] {
        let art = AirframeArticulation {
            flap_deg,
            ..Default::default()
        };
        for name in [
            "InboardLeft",
            "OutboardLeft",
            "InboardRight",
            "OutboardRight",
        ] {
            let (part, rail) = pose(&asset, &art, &format!("/P38g/Wing/FowlerRail{name}"));
            let (_, flap) = pose(&asset, &art, &format!("/P38g/Wing/Flap{name}"));
            assert!(rail.transform_vector3(DVec3::Z).distance(DVec3::Z) < 1e-6);
            let axis = part.custom_hinge_axis.unwrap();
            for s in [-0.35, 0.35] {
                let pin = axis * s;
                assert!(
                    rail.transform_point3(pin)
                        .distance(flap.transform_point3(pin))
                        < 1e-6
                );
            }
        }
    }
}

#[test]
fn p38g_control_surface_shells_share_their_visual_pivots() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    let neutral = AirframeArticulation::default();
    for sign in [-1.0, 1.0] {
        let art = AirframeArticulation {
            elevator_rad: sign * 0.24,
            rudder_rad: sign * 0.29,
            left_aileron_rad: sign * 0.17,
            right_aileron_rad: -sign * 0.22,
            ..neutral
        };
        for path in [
            "Wing/AileronLeft",
            "Wing/AileronRight",
            "Empennage/Elevator",
            "Empennage/RudderLeft",
            "Empennage/RudderRight",
        ] {
            let path = format!("/P38g/{path}");
            let (part, rest) = pose(&asset, &neutral, &path);
            let (_, moved) = pose(&asset, &art, &path);
            for t in [-0.5, 0.0, 0.5] {
                let pivot = part.custom_hinge_axis.unwrap() * t;
                assert!(
                    moved
                        .transform_point3(pivot)
                        .distance(rest.transform_point3(pivot))
                        < 1e-7,
                    "{path}, {sign}"
                );
            }
            assert!(!moved.abs_diff_eq(rest, 1e-4), "{path}, {sign}");
            if !path.contains("Rudder") {
                let (_, lower) = pose(&asset, &art, &format!("{path}Underside"));
                assert!(lower.abs_diff_eq(moved, 1e-7), "{path}, {sign}");
            }
        }
    }
}

#[test]
fn p38g_fowler_flap_and_its_carriage_stop_together_at_both_visual_limits() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    for (raw, limit) in [(-5.0, 0.0), (47.0, 40.0)] {
        let state = |flap_deg| AirframeArticulation {
            flap_deg,
            ..Default::default()
        };
        for name in [
            "InboardLeft",
            "OutboardLeft",
            "InboardRight",
            "OutboardRight",
        ] {
            for piece in [
                format!("Flap{name}"),
                format!("Flap{name}Underside"),
                format!("FowlerRail{name}"),
            ] {
                let path = format!("/P38g/Wing/{piece}");
                let (_, beyond) = pose(&asset, &state(raw), &path);
                let (_, at_limit) = pose(&asset, &state(limit), &path);
                assert!(beyond.abs_diff_eq(at_limit, 1e-7), "{path}, {raw}");
            }
        }
    }
}

#[test]
fn the_rudder_crank_and_geared_scale_track_both_tabs() {
    let asset = UsdAircraftAsset::p38g_shared().unwrap();
    for t in [-1., -0.5, 0., 0.5, 1.] {
        let art = AirframeArticulation {
            cockpit: sim_core::CockpitControls {
                trim_norm: [0., 0., t],
                ..Default::default()
            },
            trim_tab_rad: [0., 0., t * 0.28],
            ..Default::default()
        };
        for side in ["Left", "Right"] {
            let (tab, world) = pose(
                &asset,
                &art,
                &format!("/P38g/Empennage/Rudder{side}TrimTab"),
            );
            let hub = tab.control_joints.first().unwrap().origin;
            let aft = hub - DVec3::Y * 0.08;
            let dx = (world.transform_point3(aft) - tab.rest_to_aircraft.transform_point3(aft)).x;
            assert!(
                (dx - 0.08 * (t * 0.28).sin()).abs() < 1e-5,
                "{side} {t} {dx}"
            );
        }
        let draws = asset.evaluate_draws(&art, SlotCameraRole::CockpitInterior);
        let up = |name: &str| {
            draws
                .iter()
                .find_map(|d| {
                    let part = asset.parts().get(d.part_index)?;
                    part.prim_path
                        .ends_with(name)
                        .then(|| d.part_to_aircraft.transform_vector3(DVec3::Y))
                })
                .unwrap()
        };
        let dial = up("/RudderTab/Divisions");
        let hand = up("/RudderTab/Handle");
        assert!(hand.abs_diff_eq(up("/RudderTab/Pointer"), 1e-8));
        assert!(dial.abs_diff_eq(up("/RudderTab/Dial"), 1e-8));
        assert!(up("/rudder_trim/print").abs_diff_eq(DVec3::Y, 1e-8));
        assert!((dial.x + 0.98228725 * (t * 0.72).sin()).abs() < 1e-6);
        let spindle = DVec3::new(-0.221, -0.124, 1.).normalize();
        let expected = glam::DQuat::from_axis_angle(spindle, t * 2.36) * DVec3::Y;
        assert!(hand.abs_diff_eq(expected, 1e-6));
    }
}

#[test]
fn p38g_door_liners_follow_the_exterior_through_the_rendered_cycle() {
    let asset = UsdAircraftAsset::p38g().unwrap();
    let rest = asset.evaluate_draws(
        &AirframeArticulation {
            gear_pos_norm: 0.0,
            ..AirframeArticulation::default()
        },
        SlotCameraRole::External,
    );
    for extension in [0.0, 0.08, 0.16, 0.5, 1.0] {
        let draws = asset.evaluate_draws(
            &AirframeArticulation {
                gear_pos_norm: extension,
                ..AirframeArticulation::default()
            },
            SlotCameraRole::External,
        );
        let mut pairs = 0;
        for draw in &draws {
            let path = &asset.parts()[draw.part_index].prim_path;
            if !path.contains("/GearDoor") || path.ends_with("Liner") {
                continue;
            }
            let liner_path = format!("{path}Liner");
            let liner = draws
                .iter()
                .find(|d| asset.parts()[d.part_index].prim_path == liner_path)
                .expect("visible door liner");
            assert!(
                draw.part_to_aircraft
                    .abs_diff_eq(liner.part_to_aircraft, 1e-8),
                "{path}: detached liner at {extension}"
            );
            let closed = rest
                .iter()
                .find(|d| d.part_index == draw.part_index)
                .unwrap();
            if extension > 0.0 {
                assert!(
                    !draw
                        .part_to_aircraft
                        .abs_diff_eq(closed.part_to_aircraft, 1e-4),
                    "{path}: stays closed at {extension}"
                );
            }
            pairs += 1;
        }
        assert_eq!(pairs, 6);
    }
}
