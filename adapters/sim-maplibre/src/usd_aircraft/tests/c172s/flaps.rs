//! Gate spacing measured on the shared 172S switch panel.

use glam::DVec3;
use sim_core::{AirframeArticulation, CockpitControls, FlapSelector};

use super::{BuiltinAirframe, TestError, UsdAircraftAsset, pose};

#[test]
fn flap_paddle_stops_at_the_four_marks_on_the_inclined_plate() -> Result<(), TestError> {
    let asset = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let down = (-7.5 * super::FORWARD - 51. * super::UP).normalize();
    for (flap_selector, travel) in [
        (FlapSelector::Up, 0.0),
        (FlapSelector::Closed, 0.0156),
        (FlapSelector::Maneuver, 0.0223),
        (FlapSelector::Down, 0.0290),
    ] {
        let art = AirframeArticulation {
            cockpit: CockpitControls {
                flap_selector,
                ..CockpitControls::default()
            },
            ..AirframeArticulation::default()
        };
        let shift = pose(&asset, &art, "/Flap/Selector")?.transform_point3(DVec3::ZERO);
        assert!(shift.abs_diff_eq(down * travel, 1e-6));
    }
    Ok(())
}
