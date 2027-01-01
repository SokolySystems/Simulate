//! Test the submitted meshes, including the labels and the rudder light.

use super::{
    AirframeArticulation, BuiltinAirframe, PartRole, SlotCameraRole, TestError, UsdAircraftAsset,
    pose,
};
use crate::usd_aircraft::ControlChannel;

#[test]
fn the_pulled_breaker_carries_its_number_and_leaves_its_socket() -> Result<(), TestError> {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let rest = AirframeArticulation::default();
    for (index, name, legend) in [
        (0, "flap", "/Placards/Breaker0"),
        (11, "trim", "/Placards/APRating1"),
        (13, "pfd", "/Breakers/Row0/Button0"),
        (23, "xpdr", "/Breakers/Row1/Button6"),
    ] {
        let mut out = rest;
        out.electrical.set_contact(index, Some(true));
        let cap = format!("/Breakers/{name}/Cap");
        let movement = pose(&model, &out, &cap)? * pose(&model, &rest, &cap)?.inverse();
        let slide = movement.w_axis.truncate();
        assert!((slide.length() - 0.0046).abs() < 1e-8 && slide.y < -0.0045);
        for piece in [legend, &format!("/Breakers/{name}/Band")] {
            let delta = pose(&model, &out, piece)? * pose(&model, &rest, piece)?.inverse();
            assert!(delta.abs_diff_eq(movement, 1e-9), "{piece}");
        }
        for fixed in [
            "/Surround/BreakerSeats",
            "/Surround/SwitchStrip",
            "/Breakers/Brushed",
        ] {
            assert_eq!(pose(&model, &rest, fixed)?, pose(&model, &out, fixed)?);
        }
    }
    Ok(())
}

#[test]
fn only_present_controls_move_and_only_in_visible_views() -> Result<(), TestError> {
    assert!(ControlChannel::from_token("contact_64").is_none());
    assert!(ControlChannel::from_token("contact_+1").is_none());
    for (variant, count) in [(BuiltinAirframe::N642sp, 37), (BuiltinAirframe::N172sp, 28)] {
        let model = UsdAircraftAsset::builtin(variant)?;
        let mut channels = std::collections::BTreeSet::new();
        for part in model.parts() {
            assert!(!part.prim_path.contains("/Systems/"));
            for joint in &part.control_joints {
                if let ControlChannel::PanelContact(slot) = joint.channel {
                    channels.insert(slot);
                }
            }
        }
        assert_eq!(channels.len(), count);
        let mut state = AirframeArticulation::default();
        for (slot, rest, suffix) in [
            (33, true, "/Switches/bcn"),
            (32, false, "/Switches/boost"),
            (39, true, "/Surround/MasterBattery"),
        ] {
            let neutral = pose(&model, &state, suffix)?;
            state.electrical.set_contact(slot, Some(rest));
            assert_eq!(pose(&model, &state, suffix)?, neutral);
            state.electrical.set_contact(slot, Some(!rest));
            assert_ne!(pose(&model, &state, suffix)?, neutral);
        }
        for view in [SlotCameraRole::HudForward, SlotCameraRole::BellyNadir] {
            assert!(model.evaluate_draws(&state, view).is_empty());
        }
    }
    Ok(())
}

#[test]
fn each_exterior_light_follows_its_own_output() -> Result<(), TestError> {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let mut state = AirframeArticulation::default();
    state.lights.beacon_flash_norm = 0.25;
    state.lights.landing_light_norm = 0.5;
    state.electrical.strobe_norm = [0., 0.75];
    state.electrical.taxi_norm = 0.125;
    state.electrical.navigation_norm = [0.1, 0.9, 0.6];
    let draws = model.evaluate_draws(&state, SlotCameraRole::External);
    for (name, expected) in [
        ("/BeaconCore", 0.675),
        ("/StrobeLeft", 0.),
        ("/StrobeRight", 2.025),
        ("/LandingLight", 1.64),
        ("/TaxiLight", 0.41),
        ("/NavLightLeft", 0.1),
        ("/NavLightRight", 0.9),
        ("/Rudder/Filament", 0.6),
    ] {
        let actual = draws
            .iter()
            .find_map(|draw| {
                model
                    .parts()
                    .get(draw.part_index)?
                    .prim_path
                    .ends_with(name)
                    .then_some(draw.emissive_scale)
            })
            .ok_or_else(|| format!("missing {name}"))?;
        assert!((actual - expected).abs() < 1e-5, "{name} {actual}");
    }
    Ok(())
}

#[test]
fn aircraft_beacon_and_landing_light_switch_off_independently() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::embedded_n642sp()?;
    // The shared USD roles classify the lenses. Each lamp has its own power feed.
    for [beacon, landing, taxi, left, right] in [
        [0.; 5],
        [1., 0., 0., 0., 0.],
        [0., 1., 0., 0., 0.],
        [0., 0., 1., 0., 0.],
        [0., 0., 0., 1., 0.],
        [0., 0., 0., 0., 1.],
        [0.5, 0.25, 0.125, 0.75, 0.375],
    ] {
        let mut art = AirframeArticulation {
            gear_pos_norm: 1.0,
            lights: sim_core::AirframeLights {
                beacon_flash_norm: beacon,
                landing_light_norm: landing,
                ..Default::default()
            },
            ..Default::default()
        };
        art.electrical.taxi_norm = taxi;
        art.electrical.strobe_norm = [left, right];
        let draws = asset.evaluate_draws(&art, SlotCameraRole::External);
        for (lens, role, expected) in [
            ("BeaconCore", PartRole::BeaconLight, 2.70 * beacon as f32),
            ("StrobeLeft", PartRole::BeaconLight, 2.70 * left as f32),
            ("StrobeRight", PartRole::BeaconLight, 2.70 * right as f32),
            (
                "LandingLight",
                PartRole::LandingLight,
                3.28 * landing as f32,
            ),
            ("TaxiLight", PartRole::LandingLight, 3.28 * taxi as f32),
        ] {
            let path = format!("/C172/Airframe/{lens}");
            let mut seen = false;
            for draw in &draws {
                let part = asset.parts().get(draw.part_index).ok_or("missing part")?;
                if part.prim_path == path {
                    assert_eq!(part.role, role, "{lens}");
                    assert_eq!(draw.emissive_scale, expected, "{lens}");
                    assert_eq!(draw.opacity, part.material.opacity, "{lens}");
                    seen = true;
                }
            }
            assert!(seen, "missing {lens}");
        }
    }
    Ok(())
}
