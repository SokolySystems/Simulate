use glam::DVec3;
use sim_geo::Geodetic;

use super::{aircraft_at, library, slot, stamp_looking_north_at};
use crate::{
    PartRole, SlotCameraRole, UsdAircraftAsset, usd_pass::AircraftSlotView,
    usd_pass::pack_slot_draws,
};

#[test]
fn c172s_cockpit_draws_both_faces_of_the_enclosure() -> Result<(), crate::MapAdapterError> {
    for asset in [
        UsdAircraftAsset::embedded_n642sp()?,
        UsdAircraftAsset::embedded_c172s_n172sp()?,
    ] {
        check_cabin_faces(asset);
    }
    Ok(())
}

#[test]
fn c172s_hidden_wheel_keeps_the_selector_and_follow_up_indices()
-> Result<(), crate::MapAdapterError> {
    for asset in [
        UsdAircraftAsset::embedded_n642sp()?,
        UsdAircraftAsset::embedded_c172s_n172sp()?,
    ] {
        let target = Geodetic::from_degrees(40.69, -74.17, 300.0);
        let stamp = stamp_looking_north_at(&target);
        let lib = library(asset);
        let own = [aircraft_at(&target, true)];
        for hide in [false, true] {
            let view = AircraftSlotView {
                stamp: &stamp,
                sun_enu: DVec3::Z,
                daylight: 1.0,
                ownship_role: SlotCameraRole::CockpitInterior,
                slot: slot(0),
                shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
                hide_cockpit_controls: hide,
                wipers_on_glass: false,
                rain: 0.,
            };
            let draws = pack_slot_draws(&lib, &own, None, &view);
            let contains = |suffix: &str| {
                draws.iter().any(|draw| {
                    lib.get(draw.asset)
                        .and_then(|a| a.parts().get(draw.part_index))
                        .is_some_and(|p| p.prim_path.ends_with(suffix))
                })
            };
            for fixed in [
                "/Flap/Selector",
                "/FlapIndicator/Pointer",
                "/Trim/Yoke",
                "/TrimPointer/Selector",
                "/LeftPedals/Charcoal",
            ] {
                assert!(contains(fixed), "{fixed} missing at hide = {hide}");
            }
            for moving in [
                "/Pilot/ControlWheel",
                "/Copilot/ControlWheel",
                "/Pilot/DisconnectLabel",
                "/Pilot/PaddleInk",
                "/Pilot/PilotSpiral",
            ] {
                assert_eq!(contains(moving), !hide, "{moving}");
            }
        }
    }
    Ok(())
}

fn check_cabin_faces(asset: UsdAircraftAsset) {
    let target = Geodetic::from_degrees(40.69, -74.17, 300.0);
    let stamp = stamp_looking_north_at(&target);
    let lib = library(asset);
    let own = [aircraft_at(&target, true)];

    let cockpit_view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::CockpitInterior,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let external_view = AircraftSlotView {
        ownship_role: SlotCameraRole::External,
        ..cockpit_view
    };
    let interior = pack_slot_draws(&lib, &own, None, &cockpit_view);
    let exterior = pack_slot_draws(&lib, &own, None, &external_view);
    for (draws, inside) in [(&interior, true), (&exterior, false)] {
        for sheet in [
            "CabinWhite",
            "CabinTrim",
            "GearStruts",
            "Doors/Left/CabinStripe",
            "Doors/Right/CabinStripe",
            "Doors/Baggage/CabinStripe",
            "Jambs/BaggageBay",
            "NoseCowlingWhite",
            "NoseCowlingStripe",
        ] {
            let path = format!("/C172/Airframe/{sheet}");
            assert!(
                draws.iter().any(|draw| {
                    lib.get(draw.asset)
                        .and_then(|a| a.parts().get(draw.part_index))
                        .is_some_and(|part| {
                            part.prim_path == path
                                && draw.cabin_occluder == inside
                                && draw.double_sided == (inside || part.double_sided)
                        })
                }),
                "missing shell draw or wrong culling for {path}, inside={inside}"
            );
        }
        assert!(draws.iter().any(|draw| {
            lib.get(draw.asset)
                .and_then(|a| a.parts().get(draw.part_index))
                .is_some_and(|part| part.prim_path.ends_with("/LiveryRegistrationPort"))
                && !draw.cabin_occluder
                && !draw.double_sided
        }));
    }
}

#[test]
fn hiding_cockpit_controls_omits_ownship_yoke_in_interior_views() {
    let target = Geodetic::from_degrees(40.69, -74.17, 300.0);
    let stamp = stamp_looking_north_at(&target);
    let asset = UsdAircraftAsset::p38g().unwrap();
    let lib = library(asset);
    let own = [aircraft_at(&target, true)];

    let mut view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::PilotEye,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let shown = pack_slot_draws(&lib, &own, None, &view);
    let p38 = lib.get(shown.first().unwrap().asset).unwrap();
    let has_control = |draws: &[crate::usd_pass::PackedDraw]| {
        draws.iter().any(|d| {
            let p = &p38.parts()[d.part_index];
            p.role == PartRole::CockpitControl && p.prim_path.ends_with("/ControlWheel")
        })
    };
    assert!(has_control(&shown), "control wheel drawn by default");

    view.hide_cockpit_controls = true;
    let hidden = pack_slot_draws(&lib, &own, None, &view);
    assert!(
        !has_control(&hidden),
        "control wheel omitted when hide_cockpit_controls is true"
    );
}

#[test]
fn exterior_windshield_filter_includes_canopy_glazing_and_excludes_panel_cover_glass() {
    let target = Geodetic::from_degrees(40.69, -74.17, 300.0);
    let stamp = stamp_looking_north_at(&target);

    let p38_lib = library(UsdAircraftAsset::p38g().unwrap());
    let own = [aircraft_at(&target, true)];
    let p38_view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::PilotEye,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let p38_draws = pack_slot_draws(&p38_lib, &own, None, &p38_view);
    let p38 = p38_lib.get(p38_draws.first().unwrap().asset).unwrap();
    let p38_windshield: Vec<&str> = p38_draws
        .iter()
        .filter(|d| d.exterior_windshield)
        .map(|d| p38.parts()[d.part_index].prim_path.as_str())
        .collect();
    for pane in [
        "/P38g/Canopy/Glazing/Windscreen",
        "/P38g/Canopy/Glazing/Hatch",
        "/P38g/Canopy/Glazing/SideWindowLeft",
        "/P38g/Canopy/Glazing/SideWindowRight",
        "/P38g/Canopy/Glazing/Rear",
    ] {
        assert!(
            p38_windshield.contains(&pane),
            "expected exterior glazing pane {pane} in {p38_windshield:?}"
        );
    }
    assert!(
        !p38_windshield
            .iter()
            .any(|p| p.contains("InstrumentPanel") || p.contains("CoverGlass")),
        "interior dial cover glass must never receive exterior windshield rain: {p38_windshield:?}"
    );

    let c172_lib = library(UsdAircraftAsset::embedded_c172s_n172sp().unwrap());
    let c172_view = AircraftSlotView {
        ownship_role: SlotCameraRole::CockpitInterior,
        ..p38_view
    };
    let c172_draws = pack_slot_draws(&c172_lib, &own, None, &c172_view);
    let c172 = c172_lib.get(c172_draws.first().unwrap().asset).unwrap();
    assert!(
        c172_draws.iter().any(|d| d.exterior_windshield
            && c172.parts()[d.part_index]
                .prim_path
                .ends_with("/CabinGlass")),
        "C172 ownship cockpit view must mark /CabinGlass as exterior_windshield"
    );

    let traffic = [aircraft_at(&target, false)];
    let ext_view = AircraftSlotView {
        ownship_role: SlotCameraRole::External,
        ..c172_view
    };
    let traffic_draws = pack_slot_draws(&c172_lib, &traffic, None, &ext_view);
    assert!(
        traffic_draws.iter().all(|d| !d.exterior_windshield),
        "traffic aircraft glass must not receive ownship cockpit rain"
    );
}

#[test]
fn c172_mirror_drops_dial_details_but_keeps_their_self_shadows()
-> Result<(), Box<dyn std::error::Error>> {
    let target = Geodetic::from_degrees(40.69, -74.17, 3.0);
    let stamp = stamp_looking_north_at(&target);
    let lib = library(UsdAircraftAsset::embedded_c172s_n172sp()?);
    let (_, asset) = lib.asset_for(true).ok_or("missing cockpit asset")?;
    let view = AircraftSlotView {
        stamp: &stamp,
        sun_enu: DVec3::Z,
        daylight: 1.0,
        ownship_role: SlotCameraRole::CockpitInterior,
        slot: slot(0),
        shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
        hide_cockpit_controls: false,
        wipers_on_glass: false,
        rain: 0.,
    };
    let draws = pack_slot_draws(&lib, &[aircraft_at(&target, true)], None, &view);
    let mut omitted = Vec::new();
    for draw in &draws {
        let role = asset
            .parts()
            .get(draw.part_index)
            .ok_or("missing part")?
            .role;
        assert_eq!(draw.casts_shadow, !draw.translucent);
        if draw.dial_detail && draw.casts_shadow {
            assert!(role.is_cabin());
            assert!(!matches!(
                role,
                PartRole::CabinInterior | PartRole::CockpitControl | PartRole::DisplaySurface
            ));
            omitted.push(role);
        }
    }
    assert!(omitted.iter().any(|role| matches!(
        role,
        PartRole::InstrumentNeedle | PartRole::InstrumentPlate(_)
    )));
    assert!(omitted.contains(&PartRole::InstrumentDrum));
    Ok(())
}

// Interior camera culling must leave every exterior available for the mirror.
#[test]
fn c172_mirror_keeps_the_complete_opaque_exterior_from_cockpit_and_close_chase()
-> Result<(), Box<dyn std::error::Error>> {
    let stamp = stamp_looking_north_at(&Geodetic::from_degrees(40.69, -74.17, 2.0));
    for aircraft in [
        UsdAircraftAsset::embedded_c172s_n172sp()?,
        UsdAircraftAsset::embedded_n642sp()?,
    ] {
        let lib = library(aircraft);
        let (_, asset) = lib.asset_for(true).ok_or("missing ownship")?;
        let exterior = |role, forward_m: f64| {
            let view = AircraftSlotView {
                stamp: &stamp,
                sun_enu: DVec3::Z,
                daylight: 1.0,
                ownship_role: role,
                slot: slot(0),
                shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
                hide_cockpit_controls: true,
                wipers_on_glass: false,
                rain: 0.,
            };
            let target = Geodetic::from_degrees(
                stamp.anchor.lat_deg + (forward_m / stamp.render_body.radius_meters).to_degrees(),
                stamp.anchor.lon_deg,
                1.6,
            );
            let own = [aircraft_at(&target, true)];
            pack_slot_draws(&lib, &own, None, &view)
                .into_iter()
                .filter(|d| d.casts_shadow)
                .filter_map(|d| {
                    let part = asset.parts().get(d.part_index)?;
                    if !part.role.is_cabin() {
                        assert!(
                            !d.dial_detail,
                            "exterior omitted from mirror: {:?}",
                            part.role
                        );
                    }
                    (!part.role.is_cabin()
                        && part.role != PartRole::PilotFigure
                        && !part.indices.is_empty())
                    .then_some((d.part_index, part.role))
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let chase = exterior(SlotCameraRole::External, 4.0);
        for role in [
            PartRole::CabinExterior,
            PartRole::WingStructure,
            PartRole::NoseCowling,
        ] {
            assert!(chase.values().any(|&v| v == role), "missing {role:?}");
        }
        assert_eq!(exterior(SlotCameraRole::CockpitInterior, 0.0), chase);
        assert_eq!(exterior(SlotCameraRole::PilotEye, 0.0), chase);
    }
    Ok(())
}
