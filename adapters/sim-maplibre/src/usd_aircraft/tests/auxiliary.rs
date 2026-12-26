//! Panel composition and independent motion before and after the mesh handoff.

use glam::{DMat4, DVec3};
use sim_core::AirframeArticulation;
use sim_indicate::analog::auxiliary::{Movements, Window};

use crate::{PartRole, PartSurface, SlotCameraRole, UsdAircraftAsset};

#[test]
fn early_inserts_share_the_live_atlas_only_on_the_conventional_tail()
-> Result<(), Box<dyn std::error::Error>> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    for window in [
        Window::Environment,
        Window::Time,
        Window::Hours,
        Window::Fuel,
        Window::Oil,
        Window::Vacuum,
        Window::Volts,
    ] {
        let p = asset
            .parts()
            .iter()
            .find(|p| p.role == PartRole::EngineWindow(window))
            .ok_or_else(|| format!("missing {window:?}"))?;
        assert!(matches!(p.surface, PartSurface::Display { .. }));
        let uv: Vec<_> = p.vertices.iter().map(|v| v.uv).collect();
        assert_eq!(uv, [[0., 1.], [1., 1.], [1., 0.], [0., 0.]]);
    }
    let glass = UsdAircraftAsset::embedded_n642sp()?;
    assert!(
        !glass
            .parts()
            .iter()
            .any(|p| matches!(p.role, PartRole::EngineWindow(_)))
    );
    Ok(())
}

#[test]
fn auxiliary_hand_turns_at_its_local_journal_only_when_bound()
-> Result<(), Box<dyn std::error::Error>> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut hand = asset
        .parts()
        .iter()
        .find(|p| p.role == PartRole::InstrumentNeedle)
        .ok_or("missing dial needle")?
        .clone();
    let pin = DVec3::new(-0.394, 0.59755, 0.140);
    hand.rest_to_aircraft = DMat4::from_translation(pin);
    hand.needle_channel = Some(120);
    hand.prim_path = "/C172/Cabin/InstrumentPanel/Auxiliary/Egt".into();
    let one = UsdAircraftAsset::from_parts(vec![hand]);
    let mut art = AirframeArticulation::default();
    let role = SlotCameraRole::PilotEye;
    assert!(one.evaluate_draws(&art, role).is_empty());
    art.instrument_needles.auxiliary = Some(Default::default());
    for (source, degree) in [(None, -126_f64), (Some(1425.), -90.), (Some(1650.), -59.)] {
        Movements {
            egt_f: source,
            ..Default::default()
        }
        .pose(&mut art.instrument_needles);
        let draws = one.evaluate_draws(&art, role);
        let pose = draws.first().ok_or("missing hand")?.part_to_aircraft;
        let expected = DMat4::from_translation(pin) * DMat4::from_rotation_y(degree.to_radians());
        assert!(pose.abs_diff_eq(expected, 1e-6));
    }
    Ok(())
}

#[test]
fn opposed_blades_use_four_distinct_installed_journals() -> Result<(), Box<dyn std::error::Error>> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut art = AirframeArticulation::default();
    art.instrument_needles.auxiliary = Some(Default::default());
    let check =
        |art: &AirframeArticulation, degrees: [f64; 4]| -> Result<(), Box<dyn std::error::Error>> {
            let draws = asset.evaluate_draws(art, SlotCameraRole::PilotEye);
            let names = ["FuelLeft", "FuelRight", "OilTemp", "OilPressure"];
            for (i, (name, angle)) in names.into_iter().zip(degrees).enumerate() {
                let path = format!("/C172/Cabin/InstrumentPanel/Auxiliary/{name}");
                let (index, hand) = asset
                    .parts()
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.prim_path == path)
                    .ok_or(name)?;
                assert_eq!(hand.needle_channel, Some(116 + i));
                let pose = draws
                    .iter()
                    .find(|d| d.part_index == index)
                    .ok_or(name)?
                    .part_to_aircraft;
                let expected = hand.rest_to_aircraft * DMat4::from_rotation_y(angle.to_radians());
                assert!(pose.abs_diff_eq(expected, 1e-6), "{name}");
            }
            Ok(())
        };
    let mut bank = Movements {
        usable_gal: [Some(18.), Some(23.)],
        oil_temp_f: Some(180.),
        oil_psi: Some(70.),
        ..Default::default()
    };
    bank.pose(&mut art.instrument_needles);
    let left = -121. + 62. * 18. / 26.5;
    let right = 121. - 62. * 23. / 26.5;
    let pressure = 121. - 62. * 70. / 120.;
    check(&art, [left, right, -76.36, pressure])?;
    bank.usable_gal = [None, Some(23.)];
    bank.oil_temp_f = None;
    bank.pose(&mut art.instrument_needles);
    check(&art, [-126., right, -126., pressure])?;
    Movements::default().pose(&mut art.instrument_needles);
    check(&art, [-126., 126., -126., 126.])
}

#[test]
fn installed_warning_shutters_and_glide_bugs_follow_validity()
-> Result<(), Box<dyn std::error::Error>> {
    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut art = AirframeArticulation::default();
    let visible = |art: &AirframeArticulation| {
        let draws = asset.evaluate_draws(art, SlotCameraRole::PilotEye);
        [
            "/turn/Plate5/0",
            "/heading/Plate11/0",
            "/heading/Plate10/0",
            "/heading/Plate9/0",
        ]
        .map(|suffix| {
            draws.iter().any(|d| {
                asset
                    .parts()
                    .get(d.part_index)
                    .is_some_and(|p| p.prim_path.ends_with(suffix))
            })
        })
    };
    assert_eq!(visible(&art), [true, true, true, false]);
    let panel = &mut art.instrument_needles.analog;
    panel.coordinator_rad_s = Some(0.);
    panel.magnetic_rad = Some(0.6);
    let [nav, _] = &mut panel.receivers;
    nav.right = Some(0.3);
    nav.up = Some(0.1);
    assert_eq!(visible(&art), [false, false, false, true]);
    art.instrument_needles.analog.turn_flag = true;
    assert_eq!(visible(&art), [true, false, false, true]);
    art.instrument_needles.analog.magnetic_rad = None;
    assert_eq!(visible(&art), [true, true, false, true]);
    let [nav, _] = &mut art.instrument_needles.analog.receivers;
    nav.up = None;
    assert_eq!(visible(&art), [true, true, false, false]);
    art.instrument_needles.auxiliary = Some(Default::default());
    art.instrument_needles.apply_receiver_power();
    assert_eq!(visible(&art), [true, true, true, false]);
    Ok(())
}

#[test]
fn held_rose_and_bearing_survive_the_supply_cut_while_shutters_travel()
-> Result<(), Box<dyn std::error::Error>> {
    use sim_core::{SimInstant, TICKS_PER_SECOND, TickSpan, analog::auxiliary::Windows};
    use sim_indicate::analog::auxiliary::ReceiverMotion;

    let asset = UsdAircraftAsset::embedded_c172s_n172sp()?;
    let mut art = AirframeArticulation::default();
    let mut motion = ReceiverMotion::default();
    let get = |draws: &[crate::usd_aircraft::UsdPartDraw], name: &str| {
        draws.iter().find_map(|draw| {
            let part = asset.parts().get(draw.part_index)?;
            part.prim_path
                .ends_with(name)
                .then_some((draw.part_to_aircraft, draw.opacity))
        })
    };
    let n = &mut art.instrument_needles;
    n.auxiliary = Some(Windows {
        avionics_powered: true,
        ..Default::default()
    });
    n.analog.magnetic_rad = Some(1.3);
    n.analog.bug_rad = Some(0.4);
    n.analog.adf.bearing_rad = Some(4.2);
    n.analog.coordinator_rad_s = Some(0.);
    motion.pose(n, SimInstant::START);
    let on = asset.evaluate_draws(&art, SlotCameraRole::PilotEye);
    let n = &mut art.instrument_needles;
    n.auxiliary = Some(Windows::default());
    n.analog.held_heading_rad = n.analog.magnetic_rad.take();
    n.analog.turn_flag = true;
    let at = |ticks| SimInstant::START.advanced(TickSpan::from_ticks(ticks));
    motion.pose(n, at(TICKS_PER_SECOND / 20));
    let moving = asset.evaluate_draws(&art, SlotCameraRole::PilotEye);
    motion.pose(&mut art.instrument_needles, at(TICKS_PER_SECOND / 10));
    let off = asset.evaluate_draws(&art, SlotCameraRole::PilotEye);
    for suffix in [
        "/heading/Plate1",
        "/heading/Plate2/0",
        "/heading/Plate7/0",
        "/adf/indicator/Plate1",
        "/adf/indicator/Plate2/0",
    ] {
        let before = get(&on, suffix).ok_or("missing live indication")?;
        assert_eq!(get(&moving, suffix), Some(before));
        assert_eq!(get(&off, suffix), Some(before));
    }
    for suffix in ["/turn/Plate5/0", "/heading/Plate11/0"] {
        assert!(get(&on, suffix).is_none());
        let (_, full) = get(&off, suffix).ok_or("missing flag")?;
        let (_, half) = get(&moving, suffix).ok_or("missing transition")?;
        assert!(full > 0. && (half - 0.5 * full).abs() < 1e-6);
    }
    Ok(())
}
