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
