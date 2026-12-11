//! KEWR IMC-to-VMC overcast breakout approach sequence (`2,025 ft -> 1,195 ft -> 780 ft -> 400 ft`).
//!
//! Demonstrates flying on instruments inside solid overcast (`100%` whiteout, conformal HUD &
//! PFD/SVS active), descending through ragged scud at the `1,150 ft` MSL ceiling, breaking out into
//! sub-ceiling rain/mist, and acquiring visual runway/bridge contact on short final.

use std::path::{Path, PathBuf};

use sim_atmosphere::{
    CloudKind, RegionalWeatherGrid, WeatherConditions, WeatherPreset, WindPreset,
};
use sim_core::ControlInputs;
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};
use sim_maplibre::AtmosphereQuality;
use sim_scenario::{OperatorViewportMode, SimTimeScale};
use sim_scenery::CatalogVerticalDatum;

use super::grid::{settle_scenery_and_draw_rgba, stitch_2x2_grid};
use super::sun_relative_to_camera;
use crate::atmosphere_rig::regional_map_from_grid;
use crate::cockpit_rig::verify_shots::VerifyHarness;
use crate::error::AppSimError;
use crate::sky_rig::SkyFrame;

const IMC_APPROACH_STAGES: [(&str, &str, f64); 4] = [
    ("1 IN CLOUD 620M", "imc_01_in_cloud_whiteout.png", 6.2),
    ("2 BREAKOUT 365M", "imc_02_cloud_base_scud.png", 3.6),
    ("3 BELOW OVC 245M", "imc_03_below_overcast_ceiling.png", 2.3),
    ("4 FINAL 110M", "imc_04_visual_short_final.png", 0.95),
];

#[test]
#[ignore = "writes 4-stage KEWR IMC-to-VMC overcast breakout approach PNGs into $SIMULATE_VERIFY_OUT"]
fn render_kewr_imc_overcast_breakout_approach() -> Result<(), AppSimError> {
    let Some(dir) = std::env::var_os("SIMULATE_VERIFY_OUT").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir).map_err(|e| AppSimError::Screenshot {
        detail: e.to_string(),
    })?;
    let Some(mut h) = VerifyHarness::new()? else {
        return Ok(());
    };
    render_kewr_imc_breakout(&mut h, &dir)?;
    h.gpu.check_device()?;
    Ok(())
}

/// Renders the 4-stage KEWR overcast ILS breakout approach in Cockpit view with HUD + instruments.
pub(super) fn render_kewr_imc_breakout(
    h: &mut VerifyHarness,
    dir: &Path,
) -> Result<(), AppSimError> {
    let (idx, rec) = sim_scenery::builtin_airport_database()
        .by_code("KEWR")
        .ok_or_else(|| AppSimError::Screenshot {
            detail: "KEWR not found in AirportDatabase".to_owned(),
        })?;
    h.rig.supervisor_mut().set_free_airport(idx, 0);
    let graph = sim_scenery::AirportSceneryExt::to_flightbag_graph(
        rec,
        CatalogVerticalDatum::OrthometricMslEgm96,
    );
    let end = graph
        .runway_ends
        .first()
        .ok_or_else(|| AppSimError::Screenshot {
            detail: "KEWR has no runway ends".to_owned(),
        })?;
    let threshold = Geodetic::from_degrees(
        end.threshold.latitude_deg,
        end.threshold.longitude_deg,
        end.threshold.ellipsoidal_height_m,
    );
    let bearing_rad = end.true_bearing_rad;

    let cond = overcast_approach_conditions();
    let grid = RegionalWeatherGrid::synthetic_for_preset(
        end.threshold.latitude_deg,
        end.threshold.longitude_deg,
        30.0,
        WeatherPreset::Overcast,
        cond,
        201,
    );
    let regional_map = regional_map_from_grid(&grid);

    let prev_inst = true;
    h.rig.set_show_instruments(prev_inst);
    h.rig.set_show_conformal_hud(true);
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Cockpit);

    let mut panels: Vec<(&'static str, Vec<u8>)> = Vec::with_capacity(4);
    for &(label, file, dist_nm) in &IMC_APPROACH_STAGES {
        spawn_on_ils_glideslope(h, &threshold, bearing_rad, dist_nm)?;
        let sun = sun_relative_to_camera(h, OperatorViewportMode::Cockpit, 22.0, -25.0)?;
        let sky = SkyFrame::fixed_sun(BodyEllipsoid::WGS84, sun)
            .with_weather(cond, AtmosphereQuality::High)
            .with_regional_weather(&regional_map);
        let (min_f, quiet_t) = if dist_nm > 5.0 { (28, 12) } else { (16, 10) };
        let rgba = settle_scenery_and_draw_rgba(h, &sky, min_f, quiet_t, &dir.join(file))?;
        panels.push((label, rgba));
    }
    let arr: [(&str, Vec<u8>); 4] = panels.try_into().map_err(|_| AppSimError::Screenshot {
        detail: "IMC panel count mismatch".to_owned(),
    })?;
    stitch_2x2_grid(&arr, &dir.join("imc_breakout_approach_grid.png"))
}

fn overcast_approach_conditions() -> WeatherConditions {
    WeatherConditions {
        cloud_cover: 0.98,
        cloud_base_m: 350.0,
        cloud_top_m: 1_800.0,
        cloud_kind: CloudKind::Stratiform,
        cirrus_cover: 0.12,
        visibility_m: 6_800.0,
        haze_density: 0.55,
        precipitation: 0.22,
        lightning_intensity: 0.0,
        ..WeatherPreset::Overcast.default_conditions(WindPreset::Breeze, 0.05)
    }
    .sanitized()
}

fn spawn_on_ils_glideslope(
    h: &mut VerifyHarness,
    threshold: &Geodetic,
    bearing_rad: f64,
    dist_nm: f64,
) -> Result<(), AppSimError> {
    let dist_m = dist_nm * 1_852.0;
    let alt_msl_m = threshold.height_m + dist_m * 3.0_f64.to_radians().tan() + 15.0;
    let local = LocalFrame::at(threshold);
    let (sin_b, cos_b) = bearing_rad.sin_cos();
    let ahead = local.north() * cos_b + local.east() * sin_b;
    let out = ecef_to_geodetic(geodetic_to_ecef(threshold) - ahead * dist_m);
    let out_local = LocalFrame::at(&out);
    let n = ahead.dot(out_local.north());
    let e = ahead.dot(out_local.east());
    let heading_deg = e.atan2(n).to_degrees().rem_euclid(360.0);

    h.flight.spawn_airborne_at(
        out.lat_rad.to_degrees(),
        out.lon_rad.to_degrees(),
        alt_msl_m,
        heading_deg,
    )?;
    h.flight.update_system_controls(|sys| sys.gear_down = true);
    for _ in 0..10 {
        h.flight.advance_by(
            0.05,
            ControlInputs {
                throttle: 0.56,
                pitch: -0.02,
                ..ControlInputs::default()
            },
            SimTimeScale::RealTime,
        )?;
    }
    Ok(())
}
