use super::*;

#[test]
fn gunsight_combiner_dispatches_as_optical_reticle_and_other_glass_stays_plain() {
    let p38 = UsdAircraftAsset::p38g_shared().unwrap();
    let find = |suffix: &str| {
        p38.parts()
            .iter()
            .find(|p| p.prim_path.ends_with(suffix))
            .unwrap_or_else(|| panic!("missing {suffix}"))
    };
    let reflector = find("/GunsightReflector");
    let condenser = find("/GunsightCondenser");
    let windscreen = find("/Canopy/Glazing/Windscreen");
    assert_eq!(material_kind(reflector, false, true, false), KIND_GUNSIGHT);
    assert_eq!(material_kind(condenser, false, true, false), 1.0);
    assert_eq!(material_kind(windscreen, false, true, false), 1.0);
}

#[test]
fn propeller_disc_kind_distinguishes_two_three_and_four_blade_discs() {
    let mut part = UsdAircraftAsset::embedded_c172()
        .unwrap()
        .parts()
        .first()
        .cloned()
        .unwrap();
    part.prim_path = "/C172/Powerplant/PropellerDisc".to_owned();
    assert_eq!(material_kind(&part, true, true, false), 2.0);
    part.prim_path = "/P38g/PropDiscLeft".to_owned();
    assert_eq!(material_kind(&part, true, true, false), 3.0);
    part.prim_path = "/Test/Propeller/Disc3Blade".to_owned();
    assert_eq!(material_kind(&part, true, true, false), 3.0);
    part.prim_path = "/Wp3d/PropDisc1".to_owned();
    assert_eq!(material_kind(&part, true, true, false), 3.8);
    part.prim_path = "/Test/4BladeDisc".to_owned();
    assert_eq!(material_kind(&part, true, true, false), 3.8);
}

#[test]
fn the_orions_screens_light_up_in_their_own_colours_and_its_prints_do_not() {
    let orion = UsdAircraftAsset::wp3d_shared().unwrap();
    let target = Geodetic::from_degrees(38.4, -74.4, 3_000.0);
    let stamp = stamp_looking_north_at(&target);
    let view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 0.0,
        ownship_role: SlotCameraRole::CockpitInterior,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let lib = AircraftLibrary::new(orion.clone());
    let draws = pack_slot_draws(&lib, &[aircraft_at(&target, true)], None, &view);
    let mut screens: Vec<_> = draws
        .iter()
        .filter(|draw| draw.uniform.params[3] == KIND_SCREEN)
        .map(|draw| {
            let night = SCREEN_RADIANCE * SCREEN_NIGHT_SHARE;
            let metallic = orion.parts()[draw.part_index].material.metallic;
            assert_eq!(draw.uniform.emissive, [night, night, night, metallic]);
            let path = &orion.parts()[draw.part_index].prim_path;
            let [u, v, width, _] = draw.uniform.display;
            // A plate raised on a screen is one flat colour: a point of the atlas.
            let flat = path.contains("/Plate") && u > 0.0 && v > 0.0;
            assert!(width > 0.0 || flat, "{path}: a screen without a picture");
            let face = path.split("/Plate").next().unwrap();
            face.rsplit('/').nth(1).unwrap()
        })
        .collect();
    screens.sort_unstable();
    screens.dedup();
    assert_eq!(
        screens,
        [
            "avaps_dropsonde_display",
            "copilot_attitude",
            "copilot_situation",
            "directional_gyro",
            "doppler_tdr_console",
            "flight_director_profile",
            "gyro_horizon",
            "laptop_chart",
            "weather_radar_ppi",
        ]
    );
    let find = |suffix: &str| {
        let mut parts = orion.parts().iter();
        parts.find(|part| part.prim_path.ends_with(suffix)).unwrap()
    };
    for print in [
        "/flight_airspeed/airspeed",
        "/standby_attitude/gauge",
        "/Placards/VmoMmoLimits",
        "/flight_level_log/print",
    ] {
        assert_eq!(
            material_kind(find(print), false, false, false),
            KIND_DISPLAY
        );
    }
}

#[test]
fn the_orions_antenna_wires_blend_over_the_sky_with_their_true_radius() {
    let orion = UsdAircraftAsset::wp3d_shared().unwrap();
    let target = Geodetic::from_degrees(38.4, -74.4, 3_000.0);
    let stamp = stamp_looking_north_at(&target);
    let view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::External,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let lib = AircraftLibrary::new(orion.clone());
    let draws = pack_slot_draws(&lib, &[aircraft_at(&target, true)], None, &view);
    let wires: Vec<_> = draws
        .iter()
        .filter(|draw| draw.uniform.params[3] == KIND_STRAND)
        .collect();
    assert_eq!(wires.len(), 1);
    let [wire] = wires[..] else { return };
    assert_eq!(wire.uniform.display[0], sim_wp3d::HF_WIRE_RADIUS_M);
    assert!(wire.translucent && wire.post_weather && !wire.casts_shadow);
    // The mast they hang from stays solid.
    let mast = |p: &crate::UsdMeshPart| p.prim_path.ends_with("/DorsalHfWiresHardware");
    let index = orion.parts().iter().position(mast).unwrap();
    assert!(
        draws
            .iter()
            .any(|d| d.part_index == index && !d.translucent)
    );
}
