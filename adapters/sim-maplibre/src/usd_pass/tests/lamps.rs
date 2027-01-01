//! The lamps on a panel, which avionics light.

use std::sync::Arc;

use glam::DVec3;
use sim_geo::Geodetic;

use super::{aircraft_at, library, slot, stamp_looking_north_at};
use crate::usd_aircraft::ControlChannel;
use crate::{
    PartRole, SlotCameraRole, UsdAircraftAsset, usd_pass::AircraftLibrary,
    usd_pass::AircraftSlotView, usd_pass::pack_slot_draws,
};

/// Two lamps, and what their materials give off at full brightness.
const LAMPS: [(&str, [f32; 3]); 2] = [
    ("/C172/Panel/Lamps/One", [2.0, 1.0, 0.5]),
    ("/C172/Panel/Lamps/Two", [1.0, 1.0, 1.0]),
];

/// The Skyhawk with two of its fittings made into lamps, the second on a moving control.
fn with_lamps() -> UsdAircraftAsset {
    let asset = UsdAircraftAsset::embedded_n642sp().unwrap();
    let mut parts = asset.parts().to_vec();
    // The first animated part may be a flap lever, pedestal wheel or pedal.
    // Use a column that carries both of the yoke rotations.
    let joints = parts
        .iter()
        .find(|p| {
            [ControlChannel::Roll, ControlChannel::Pitch]
                .into_iter()
                .all(|axis| p.control_joints.iter().any(|c| c.channel == axis))
        })
        .map(|p| p.control_joints.clone());
    let fittings = parts
        .iter_mut()
        .filter(|part| part.role == PartRole::CabinInterior);
    for (part, (path, emission)) in fittings.zip(LAMPS) {
        part.prim_path = path.to_owned();
        part.role = PartRole::PanelLamp;
        part.material.emissive_rgb = emission;
    }
    let on_the_yoke = parts.iter_mut().find(|part| part.prim_path == LAMPS[1].0);
    on_the_yoke.unwrap().control_joints = joints.unwrap();
    UsdAircraftAsset::from_parts(parts)
}

/// What each lamp gives off in the pilot's view, and `None` for one that is not drawn.
fn seen(lib: &AircraftLibrary, ownship: bool, hide_the_yoke: bool) -> [Option<[f32; 3]>; 2] {
    let target = Geodetic::from_degrees(40.69, -74.17, 300.0);
    let stamp = stamp_looking_north_at(&target);
    let view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::CockpitInterior,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: hide_the_yoke,
        wipers_on_glass: false,
        rain: 0.,
    };
    let draws = pack_slot_draws(lib, &[aircraft_at(&target, ownship)], None, &view);
    LAMPS.map(|(path, _)| {
        let draw = draws.iter().find(|draw| {
            let part = lib
                .get(draw.asset)
                .and_then(|a| a.parts().get(draw.part_index));
            part.is_some_and(|part| part.prim_path == path)
        });
        let [r, g, b, _] = draw?.uniform.emissive;
        Some([r, g, b])
    })
}

const DARK: [f32; 3] = [0.0; 3];

fn paths(of: &[usize]) -> Vec<String> {
    of.iter().map(|&lamp| LAMPS[lamp].0.to_owned()).collect()
}

#[test]
fn a_lamp_is_drawn_dark_until_the_avionics_light_it() {
    let mut lib = library(with_lamps());
    assert_eq!(seen(&lib, true, false), [Some(DARK); 2]);
    // One of them is told of, half as bright and in another colour than its lens.
    lib.light_ownship_lamps(&paths(&[0]), &[[0.5, 0.25, 1.0]]);
    let through_the_lens = Some([1.0, 0.25, 0.5]);
    assert_eq!(seen(&lib, true, false), [through_the_lens, Some(DARK)]);
    lib.light_ownship_lamps(&paths(&[0, 1]), &[DARK, [1.0; 3]]);
    assert_eq!(seen(&lib, true, false), [Some(DARK), Some([1.0; 3])]);
    // No other aircraft has them.
    assert_eq!(seen(&lib, false, false), [Some(DARK); 2]);
    lib.light_ownship_lamps(&[], &[]);
    assert_eq!(seen(&lib, true, false), [Some(DARK); 2]);
}

#[test]
fn the_lamps_are_found_again_in_another_airframe() {
    let mut lib = library(UsdAircraftAsset::embedded_n642sp().unwrap());
    lib.light_ownship_lamps(&paths(&[0, 1]), &[[0.5; 3]; 2]);
    assert_eq!(seen(&lib, true, false), [None; 2], "it has none");
    lib.set_custom_ownship(Arc::new(with_lamps()));
    let half = LAMPS.map(|(_, emission)| Some(emission.map(|part| 0.5 * part)));
    assert_eq!(seen(&lib, true, false), half);
}

#[test]
fn a_lamp_on_the_yoke_is_hidden_with_it() {
    let mut lib = library(with_lamps());
    lib.light_ownship_lamps(&paths(&[1]), &[[1.0; 3]]);
    assert_eq!(seen(&lib, true, false), [Some(DARK), Some(LAMPS[1].1)]);
    assert_eq!(seen(&lib, true, true), [Some(DARK), None]);
}
