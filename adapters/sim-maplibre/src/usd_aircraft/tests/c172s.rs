//! Assembled S variant, from verified layer stacks through to submitted part transforms.

use glam::{DMat4, DVec3};
use sim_core::{
    AirframeArticulation, CockpitControls, FlapSelector,
    analog::{Receiver, Sense},
};
use sim_indicate::analog::Input;

use super::{
    BuiltinAirframe, MapAdapterError, PartRole, PartSurface, SlotCameraRole, UsdAircraftAsset,
};

type TestError = Box<dyn std::error::Error>;

pub(super) fn check_panel(asset: &UsdAircraftAsset) {
    assert!(asset.display_atlas().is_some());
    let surfaces: Vec<_> = asset
        .parts()
        .iter()
        .filter(|p| p.role == PartRole::DisplaySurface)
        .collect();
    assert_eq!(
        surfaces
            .iter()
            .filter(|p| p.prim_path.contains("/Instruments/"))
            .count(),
        15
    );
    assert_eq!(
        asset
            .parts()
            .iter()
            .filter(|p| matches!(p.role, PartRole::NavReadout(_)))
            .count(),
        5
    );
    assert!(
        !asset
            .parts()
            .iter()
            .any(|p| p.prim_path.contains("/Avionics/"))
    );
    for input in [
        Input::Nav1,
        Input::Nav2,
        Input::Adf,
        Input::Dme,
        Input::Transponder,
    ] {
        assert!(
            asset
                .parts()
                .iter()
                .any(|p| p.role == PartRole::NavReadout(input)
                    && matches!(p.surface, PartSurface::Display { .. }))
        );
    }
    let lamps = asset
        .parts()
        .iter()
        .filter(|p| p.prim_path.contains("/MarkerLamps/Plate"));
    assert_eq!(
        lamps
            .filter(|p| matches!(p.surface, PartSurface::Screen { .. }))
            .count(),
        3
    );
    assert!(
        surfaces
            .iter()
            .any(|p| p.prim_path.ends_with("/Placards/Power"))
    );
    for part in surfaces {
        assert!(
            matches!(part.surface, PartSurface::Display { .. }),
            "{}",
            part.prim_path
        );
    }
    assert!(
        asset
            .parts()
            .iter()
            .any(|p| { p.prim_path.ends_with("/InstrumentInsert") && p.detail.grain_pitch_m > 0. })
    );
    check_window(asset);
}

fn check_window(asset: &UsdAircraftAsset) {
    let art = AirframeArticulation::default();
    let window = asset.evaluate_draws(&art, SlotCameraRole::LeftCabinWindow);
    assert!(window.iter().all(|d| {
        asset
            .parts()
            .get(d.part_index)
            .is_some_and(|p| !p.role.is_cabin())
    }));
    assert!(window.iter().any(|d| {
        asset
            .parts()
            .get(d.part_index)
            .is_some_and(|p| p.role == PartRole::WingStrut)
    }));
}

#[test]
fn only_the_enclosed_cabin_receives_daytime_adaptation() -> Result<(), TestError> {
    let part = PartRole::CabinInterior;
    let eye = SlotCameraRole::PilotEye;
    for enclosed in [BuiltinAirframe::N642sp, BuiltinAirframe::DEcjb] {
        let asset = UsdAircraftAsset::builtin(enclosed)?;
        if enclosed == BuiltinAirframe::DEcjb {
            check_panel(&asset);
        } else {
            check_window(&asset);
        }
        assert_eq!(asset.cabin_daylight(part, eye, 0.8), 0.8);
        assert_eq!(asset.cabin_daylight(part, eye, 0.), 0.);
        assert_eq!(asset.cabin_daylight(PartRole::NoseCowling, eye, 1.), 0.);
        assert_eq!(asset.cabin_daylight(part, SlotCameraRole::External, 1.), 0.);
    }
    let open = UsdAircraftAsset::builtin(BuiltinAirframe::C172)?;
    assert_eq!(open.cabin_daylight(part, eye, 1.), 0.);
    assert!(open.display_atlas().is_none());
    Ok(())
}

#[test]
fn n642sp_has_five_dark_screens_and_only_the_shared_compass() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let root = "/C172/Cabin/InstrumentPanel/Avionics";
    let parts = asset.parts();
    assert!(parts.iter().all(|part| {
        (!part.prim_path.contains("/Instruments/")
            || part.prim_path.contains("/glareshield/compass"))
            && !matches!(part.role, PartRole::NavReadout(_))
            && !part.prim_path.contains("/Radios/")
            && !part.prim_path.ends_with("/InstrumentInsert")
    }));
    let screens: Vec<_> = parts
        .iter()
        .filter(|part| {
            part.role == PartRole::DisplaySurface
                && part.prim_path.starts_with(root)
                && part.prim_path.ends_with("/Screen")
        })
        .collect();
    assert_eq!(screens.len(), 5);
    for path in [
        "/Instruments/glareshield/compass",
        "/Placards/Registration",
        "/Placards/Master",
    ] {
        assert!(
            parts.iter().any(|part| part.prim_path.ends_with(path)
                && matches!(part.surface, PartSurface::Display { .. })),
            "{path}"
        );
    }
    for unit in [
        "MainDisplay",
        "StandbyDisplay",
        "Navigator",
        "SecondRadio",
        "Transponder",
    ] {
        let path = format!("{root}/{unit}/Screen");
        let screen = screens
            .iter()
            .find(|part| part.prim_path == path)
            .ok_or_else(|| format!("missing {path}"))?;
        assert_eq!(screen.vertices.len(), 4);
        assert_eq!(screen.indices.len(), 6);
        assert_eq!(screen.material.emissive_rgb, [0.; 3]);
        assert!(
            screen
                .vertices
                .iter()
                .all(|v| v.occlusion == 1. && v.window == crate::usd_aircraft::WindowLight::NONE)
        );
        let uv: Vec<_> = screen.vertices.iter().map(|v| v.uv).collect();
        assert_eq!(uv, [[0., 1.], [1., 1.], [1., 0.], [0., 0.]]);
        assert!(pose(&asset, &AirframeArticulation::default(), &path)?.is_finite());
    }
    let wheel = format!("{root}/ModeController/PitchWheel");
    assert!(pose(&asset, &AirframeArticulation::default(), &wheel)?.is_finite());
    Ok(())
}

#[test]
fn a_placard_without_any_instruments_gets_lettering() -> Result<(), TestError> {
    use crate::usd_aircraft::dials::{Inscription, attach_pack};

    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let mut part = asset
        .parts()
        .iter()
        .find(|p| p.prim_path.ends_with("/Placards/Master"))
        .ok_or("missing master legend")?
        .clone();
    part.surface = PartSurface::Material;
    let plate = Inscription {
        path: part.prim_path.clone(),
        text: "MASTER".to_owned(),
        ink_edges: Vec::new(),
        stencil_srgb: None,
    };
    let mut parts = vec![part];
    let pack = sim_pack::builtin_c172s_package()?;
    let ink = pack.instrument_pack().ok_or("no instrument pack")?;
    assert!(attach_pack(&mut parts, ink, vec![plate], Default::default(), &[]).is_some());
    assert!(
        parts
            .iter()
            .any(|p| matches!(p.surface, PartSurface::Display { .. }))
    );
    Ok(())
}

#[test]
fn imported_172s_paint_keeps_the_trainer_panel() -> Result<(), TestError> {
    let pack = sim_pack::builtin_c172s_package()?;
    let spec = pack
        .asset("usd/n172sp_livery.json")
        .ok_or("missing paint spec")?;
    let overlay = pack
        .asset("usd/n172sp_livery.usda")
        .ok_or("missing paint layer")?;
    let bundle = sim_pack::ExternalLiveryBundle::from_spec_and_usda_bytes(spec, overlay)?;
    let asset = UsdAircraftAsset::from_external_livery(&pack, &bundle)?;
    check_panel(&asset);
    Ok(())
}

fn pose(
    asset: &UsdAircraftAsset,
    art: &AirframeArticulation,
    suffix: &str,
) -> Result<DMat4, TestError> {
    asset
        .evaluate_draws(art, SlotCameraRole::PilotEye)
        .into_iter()
        .find_map(|draw| {
            let p = asset.parts().get(draw.part_index)?;
            p.prim_path
                .ends_with(suffix)
                .then_some(draw.part_to_aircraft)
        })
        .ok_or_else(|| format!("missing draw for {suffix}").into())
}

#[test]
fn drum_roll_and_pitch_compose_behind_fixed_gyro_and_warning() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut art = AirframeArticulation::default();
    let drum = "/attitude/Plate1";
    let fixed = "/attitude/Plate4/0";
    let warning = "/attitude/Plate5/0";
    let background = pose(&asset, &art, drum)?;
    let aircraft = pose(&asset, &art, fixed)?;
    assert!(pose(&asset, &art, warning).is_ok());
    let radius = 0.079375 * 0.5 * 0.86;
    for sign in [-1_f32, 1.] {
        let bank = 0.42 * sign;
        art.instrument_needles.analog.attitude_rad = Some([bank, (sign * 10.).to_radians()]);
        let movement = DMat4::from_rotation_y(-f64::from(bank))
            * DMat4::from_translation(-DVec3::Z * (radius * 0.21 * f64::from(sign)));
        assert!(pose(&asset, &art, drum)?.abs_diff_eq(background * movement, 1e-6));
        assert_eq!(pose(&asset, &art, fixed)?, aircraft);
        assert!(pose(&asset, &art, warning).is_err());
    }
    Ok(())
}

#[test]
fn two_heads_share_nav_one_while_nav_two_holds_its_own_course() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut art = AirframeArticulation::default();
    let lateral = "/nav_1/indicator/Plate4/0";
    let glide = "/nav_1/indicator/Plate5/0";
    let secondary = "/nav_2/indicator/Plate3/0";
    let hsi = "/heading/Plate3/0";
    let bugs = "/heading/Plate9/0";
    for suffix in [lateral, glide, secondary, hsi, bugs] {
        assert!(pose(&asset, &art, suffix).is_err());
    }
    let one = Receiver {
        course_rad: 0.9,
        sense: Sense::Localizer,
        right: Some(0.6),
        up: Some(-0.4),
        ..Receiver::default()
    };
    let two = Receiver {
        course_rad: 0.2,
        sense: Sense::From,
        right: Some(-0.3),
        ..Receiver::default()
    };
    art.instrument_needles.analog.receivers = [one, two];
    art.instrument_needles.analog.magnetic_rad = Some(0.);
    let bar = pose(&asset, &art, hsi)?;
    let needle = pose(&asset, &art, lateral)?;
    let vertical = pose(&asset, &art, glide)?;
    let other = pose(&asset, &art, secondary)?;
    assert!(pose(&asset, &art, bugs).is_ok());
    art.instrument_needles.analog.magnetic_rad = Some(1.);
    assert_ne!(bar, pose(&asset, &art, hsi)?);
    assert_eq!(needle, pose(&asset, &art, lateral)?);
    assert_eq!(vertical, pose(&asset, &art, glide)?);
    art.instrument_needles.analog.receivers = [Receiver::default(), two];
    assert_eq!(other, pose(&asset, &art, secondary)?);
    for suffix in [lateral, glide, hsi, bugs] {
        assert!(pose(&asset, &art, suffix).is_err());
    }
    Ok(())
}

#[test]
fn both_seats_and_the_engine_controls_follow_their_commands() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    for sign in [-1., 1.] {
        let power = (1. + sign) * 0.5;
        let art = AirframeArticulation {
            cockpit: CockpitControls {
                pitch_norm: sign,
                roll_norm: sign,
                yaw_norm: sign,
                throttle_norm: [power, 0.],
                mixture_norm: [1. - power, 0.],
                trim_norm: [0., sign, 0.],
                flap_selector: FlapSelector::Down,
                ..CockpitControls::default()
            },
            ..AirframeArticulation::default()
        };
        for (seat, x) in [("Pilot", -0.229), ("Copilot", 0.234)] {
            let pivot = DVec3::new(x, 0.410, 0.049);
            let wheel = pose(&asset, &art, &format!("/{seat}/ControlWheel"))?;
            let rotated = wheel.transform_vector3(DVec3::Z);
            assert!(rotated.x * sign > 0.98);
            assert!(
                wheel
                    .transform_point3(pivot)
                    .abs_diff_eq(pivot - sign * DVec3::Y * 0.069, 1e-6)
            );
        }
        // The lower fascia rises 51 mm for a 7.5 mm forward offset.
        let push = DVec3::new(0., 51., -7.5).normalize();
        for (suffix, expected) in [
            ("/LeftPedals/Charcoal", -DVec3::Y * sign * 0.048),
            ("/RightPedals/Charcoal", DVec3::Y * sign * 0.048),
            ("/throttle_left/Yoke", push * power * 0.062),
            ("/mixture_left/Red", push * (1. - power) * 0.062),
            ("/TrimPointer/Selector", -DVec3::Z * sign * 0.055),
        ] {
            let shift = pose(&asset, &art, suffix)?.transform_point3(DVec3::ZERO);
            assert!(
                shift.abs_diff_eq(expected, 1e-6),
                "{suffix} moved to {shift}"
            );
        }
    }
    Ok(())
}

mod flaps;

#[test]
fn struts_and_brakes_follow_their_wheel_centres_without_spinning() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let art = AirframeArticulation {
        gear_pos_norm: 1.,
        gear_compression_m: [0.043, 0.027, 0.033],
        nosewheel_steer_rad: 0.2,
        flap_deg: 25.,
        left_aileron_rad: 0.13,
        right_aileron_rad: -0.14,
        ..AirframeArticulation::default()
    };
    let spinning = AirframeArticulation {
        wheel_phase_rad: [1., 2., 3.],
        ..art
    };
    for (wheel, finish, travel) in [
        ("NoseWheel", "WhitePaint", 0.043),
        ("WheelLeft", "Forging", 0.027),
        ("WheelRight", "Forging", 0.033),
    ] {
        let carrier = format!("/{wheel}/Carrier/{finish}");
        let tire = format!("/{wheel}/Tire");
        let at_rest = pose(&asset, &AirframeArticulation::default(), &tire)?;
        let fixed = pose(&asset, &art, &carrier)?;
        let moving = pose(&asset, &spinning, &tire)?;
        assert!(fixed.abs_diff_eq(pose(&asset, &spinning, &carrier)?, 1e-8));
        assert!(fixed.abs_diff_eq(pose(&asset, &art, &tire)?, 1e-8));
        assert!(!fixed.abs_diff_eq(moving, 1e-5));
        let centre = fixed.transform_point3(DVec3::ZERO);
        assert!(centre.abs_diff_eq(moving.transform_point3(DVec3::ZERO), 1e-8));
        assert!((centre.z - at_rest.transform_point3(DVec3::ZERO).z - travel).abs() < 1e-6);
        if wheel == "NoseWheel" {
            assert!(fixed.transform_vector3(DVec3::Y).x > 0.19);
        }
    }
    for name in ["FlapLeft", "FlapRight", "AileronLeft", "AileronRight"] {
        let surface = pose(&asset, &art, &format!("/{name}/Surface"))?;
        let ridges = pose(&asset, &art, &format!("/{name}/Pressings"))?;
        assert!(surface.abs_diff_eq(ridges, 1e-6), "{name}");
    }
    Ok(())
}

#[test]
fn the_spring_ends_follow_the_axles_and_stay_in_the_sill() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let art = AirframeArticulation {
        gear_compression_m: [0.06, 0.052, 0.028],
        wheel_phase_rad: [0.7, 0.8, 0.9],
        ..AirframeArticulation::default()
    };
    for (hand, side) in [("Left", -1.), ("Right", 1.)] {
        let name = format!("/MainGearLeg{hand}");
        let spring = pose(&asset, &art, &name)?;
        let wheel = pose(&asset, &art, &format!("/Wheel{hand}/Tire"))?;
        let boss = wheel.transform_point3(-DVec3::X * side * 0.132);
        assert!(spring.transform_point3(DVec3::ZERO).abs_diff_eq(boss, 1e-6));
        let sill = DVec3::new(side * 0.486, -0.418, -0.654);
        let neutral = pose(&asset, &AirframeArticulation::default(), &name)?;
        let loaded = spring.transform_point3(neutral.inverse().transform_point3(sill));
        assert!((loaded.z - sill.z).abs() < 0.005);
        assert!(loaded.x.abs() < sill.x.abs());
    }
    Ok(())
}

#[test]
fn right_elevator_trim_tab_articulates_in_the_elevator_frame() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let neutral = AirframeArticulation::default();
    let el_rest = pose(&asset, &neutral, "/Elevator/Surface")?;
    let tab_rest = pose(&asset, &neutral, "/Elevator/TrimTab/Surface")?;
    assert!(el_rest.abs_diff_eq(tab_rest, 1e-8));
    let art = AirframeArticulation {
        elevator_rad: 0.20,
        trim_tab_rad: [0., 0.18, 0.],
        ..neutral
    };
    let el_moved = pose(&asset, &art, "/Elevator/Surface")?;
    let tab_moved = pose(&asset, &art, "/Elevator/TrimTab/Surface")?;
    assert!(!el_moved.abs_diff_eq(tab_moved, 1e-3));
    let tab_part = asset
        .parts()
        .iter()
        .find(|p| p.prim_path.ends_with("/Elevator/TrimTab/Surface"))
        .ok_or("missing Elevator/TrimTab/Surface")?;
    let joint = tab_part
        .control_joints
        .first()
        .ok_or("missing TrimTab joint")?;
    // The hinge line stays attached to the elevator while the tab's aft edge deflects opposite.
    assert!(
        el_moved
            .transform_point3(joint.origin)
            .abs_diff_eq(tab_moved.transform_point3(joint.origin), 1e-6)
    );
    let te = joint.origin - DVec3::Y * 0.10;
    let dz = (tab_moved.transform_point3(te) - el_moved.transform_point3(te)).z;
    assert!(
        dz > 0.015,
        "positive pitch trim should deflect tab TE up: dz={dz}"
    );
    Ok(())
}

#[test]
fn malformed_authored_controls_are_reported_before_drawing() {
    for (channel, axis) in [("unknown", "0,1,0"), ("roll", "0,0,0")] {
        let text = format!(
            r#"#usda 1.0
def Cube "Bad"
{{
    custom token sim:partRole = "cockpit_control"
    custom token sim:control0:channel = "{channel}"
    custom double3 sim:control0:origin = (0,0,0)
    custom double3 sim:control0:axis = ({axis})
    custom double sim:control0:perUnit = 1
    custom double sim:control0:rest = 0
    custom bool sim:control0:slides = false
}}
"#
        );
        let err = UsdAircraftAsset::from_usd_bytes("bad.usda", text.into_bytes()).err();
        assert!(
            matches!(&err,Some(MapAdapterError::OpenUsd{detail}) if detail.contains("sim:control0") && detail.contains("/Bad")),
            "{err:?}"
        );
    }
}
