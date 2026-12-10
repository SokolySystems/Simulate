//! Visual audit shots for atmosphere, volumetric clouds, JONSWAP water, lighting,
//! Flight Hub weather UI, and the upgraded architectural hangar studio.

mod grid;
mod imc_approach;

use std::path::{Path, PathBuf};

use glam::DVec3;
use sim_atmosphere::{RegionalWeatherGrid, WeatherPreset, WindPreset};
use sim_core::ControlInputs;
use sim_geo::{BodyEllipsoid, LocalFrame, ecef_to_geodetic};
use sim_maplibre::AtmosphereQuality;
use sim_render::{OverlayQuad, ViewportRect};
use sim_scenario::{OperatorViewportMode, SimTimeScale};
use sim_scenery::AirportDatabase;

use super::{SHOT_SIZE, VerifyHarness, poll_gpu};
use crate::atmosphere_rig::{AtmosphereRig, regional_map_from_grid};
use crate::error::AppSimError;
use crate::esc_menu::{HubTab, HubView, MenuInput, OverlayContent, SpawnMode};
use crate::gallery::save_png;
use crate::sky_rig::SkyFrame;
use grid::{settle_scenery_and_draw, settle_scenery_and_draw_rgba, stitch_2x3_comparison_grid};

#[test]
#[ignore = "writes 1280x720 atmosphere/clouds/water/comparison PNGs into $SIMULATE_VERIFY_OUT"]
fn render_atmosphere_weather_water_audit_shots() -> Result<(), AppSimError> {
    let Some(dir) = std::env::var_os("SIMULATE_VERIFY_OUT").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir).map_err(|e| AppSimError::Screenshot {
        detail: e.to_string(),
    })?;
    let Some(mut h) = VerifyHarness::new()? else {
        return Ok(());
    };
    h.rig.set_show_instruments(false);
    h.rig.set_show_conformal_hud(false);

    render_golden_hour_alps(&mut h, &dir.join("atmo_01_golden_hour_alps.png"))?;
    render_kewr_weather_comparison(&mut h, &dir)?;
    render_misty_dawn_cockpit(&mut h, &dir.join("atmo_04_misty_dawn_cockpit.png"))?;
    render_dusk_hub_weather(&mut h, &dir.join("atmo_05_dusk_hub_weather.png"))?;
    h.draw_hub_tab(HubTab::Hangar, None, &dir.join("atmo_06_hangar_studio.png"))?;
    imc_approach::render_kewr_imc_breakout(&mut h, &dir)?;

    h.gpu.check_device()?;
    Ok(())
}

fn spawn_airborne_at(
    h: &mut VerifyHarness,
    codes: &[&str],
    ticks: usize,
) -> Result<(), AppSimError> {
    let db = AirportDatabase::builtin();
    let (idx, rec) =
        codes
            .iter()
            .find_map(|c| db.by_code(c))
            .ok_or_else(|| AppSimError::Screenshot {
                detail: format!("none of airports {codes:?} found in AirportDatabase"),
            })?;
    h.rig.supervisor_mut().set_free_airport(idx, 0);
    h.flight
        .spawn_at_airport_record(rec, 0, SpawnMode::ShortFinal)?;
    h.flight.update_system_controls(|sys| sys.gear_down = false);
    for _ in 0..ticks {
        h.flight.advance_by(
            0.05,
            ControlInputs {
                throttle: 0.72,
                ..ControlInputs::default()
            },
            SimTimeScale::RealTime,
        )?;
    }
    Ok(())
}

fn sun_relative_to_camera(
    h: &VerifyHarness,
    mode: OperatorViewportMode,
    elev_deg: f64,
    azim_offset_deg: f64,
) -> Result<DVec3, AppSimError> {
    let cam = h.flight.display_camera(mode)?;
    let up = LocalFrame::at(&ecef_to_geodetic(cam.pose.position_ecef)).up();
    let fwd = (cam.pose.orientation * DVec3::NEG_Z).normalize();
    let horiz_fwd = (fwd - up * fwd.dot(up)).normalize();
    let horiz_right = horiz_fwd.cross(up).normalize();
    let az = azim_offset_deg.to_radians();
    let el = elev_deg.to_radians();
    let horiz = (horiz_fwd * az.cos() + horiz_right * az.sin()).normalize();
    Ok((horiz * el.cos() + up * el.sin()).normalize())
}

fn sky_with_preset(
    sun_ecef: DVec3,
    preset: WeatherPreset,
    wind: WindPreset,
    exposure_ev: f32,
) -> SkyFrame<'static> {
    SkyFrame::fixed_sun(BodyEllipsoid::WGS84, sun_ecef).with_weather(
        preset.default_conditions(wind, exposure_ev),
        AtmosphereQuality::High,
    )
}

fn render_golden_hour_alps(h: &mut VerifyHarness, out: &Path) -> Result<(), AppSimError> {
    spawn_airborne_at(h, &["KEWR"], 42)?;
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Chase);
    let sun = sun_relative_to_camera(h, OperatorViewportMode::Chase, 9.5, 26.0)?;
    let mut cond = WeatherPreset::Scattered.default_conditions(WindPreset::Breeze, 0.0);
    cond.cloud_base_m = 2200.0;
    cond.cloud_top_m = 4400.0;
    let sky =
        SkyFrame::fixed_sun(BodyEllipsoid::WGS84, sun).with_weather(cond, AtmosphereQuality::High);
    settle_scenery_and_draw(h, &sky, 35, 16, out)
}

const KEWR_CMP_SPECS: [(&str, &str, WeatherPreset, WindPreset, f64, f64, f32); 6] = [
    (
        "CLEAR",
        "cmp_01_clear.png",
        WeatherPreset::Clear,
        WindPreset::Calm,
        38.0,
        26.0,
        0.0,
    ),
    (
        "FAIR CUMULUS",
        "cmp_02_fair_cumulus.png",
        WeatherPreset::FairCumulus,
        WindPreset::Moderate,
        38.0,
        26.0,
        0.0,
    ),
    (
        "BROKEN GOLDEN",
        "cmp_03_broken_golden.png",
        WeatherPreset::Broken,
        WindPreset::Moderate,
        11.0,
        22.0,
        0.05,
    ),
    (
        "OVERCAST",
        "cmp_04_overcast.png",
        WeatherPreset::Overcast,
        WindPreset::Breeze,
        28.0,
        -30.0,
        0.0,
    ),
    (
        "STORM + GALE",
        "cmp_05_storm_gale.png",
        WeatherPreset::Storm,
        WindPreset::Gale,
        20.0,
        -38.0,
        -0.05,
    ),
    (
        "MISTY DAWN",
        "cmp_06_misty_dawn.png",
        WeatherPreset::MistyDawn,
        WindPreset::Calm,
        4.5,
        16.0,
        0.10,
    ),
];

fn render_kewr_weather_comparison(h: &mut VerifyHarness, dir: &Path) -> Result<(), AppSimError> {
    spawn_airborne_at(h, &["KEWR"], 38)?;
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Chase);

    let mut panels: Vec<(&'static str, Vec<u8>)> = Vec::with_capacity(6);
    for (idx, &(label, file, preset, wind, el, az, ev)) in KEWR_CMP_SPECS.iter().enumerate() {
        let sun = sun_relative_to_camera(h, OperatorViewportMode::Chase, el, az)?;
        let cond = preset.default_conditions(wind, ev);
        let regional_opt =
            matches!(preset, WeatherPreset::Overcast | WeatherPreset::Storm).then(|| {
                let grid = RegionalWeatherGrid::synthetic_for_preset(
                    40.6925,
                    -74.1687,
                    30.0,
                    preset,
                    cond,
                    (idx as u64).wrapping_add(10),
                );
                regional_map_from_grid(&grid)
            });
        let mut sky = sky_with_preset(sun, preset, wind, ev);
        if let Some(ref map) = regional_opt {
            sky = sky.with_regional_weather(map);
        }
        let (min_frames, quiet_target) = if idx == 0 { (35, 16) } else { (14, 10) };
        let rgba =
            settle_scenery_and_draw_rgba(h, &sky, min_frames, quiet_target, &dir.join(file))?;
        if preset == WeatherPreset::FairCumulus {
            save_png(
                &dir.join("atmo_02_kewr_bridges_hd.png"),
                SHOT_SIZE,
                rgba.clone(),
            )?;
        }
        panels.push((label, rgba));
    }
    let arr: [(&str, Vec<u8>); 6] = panels.try_into().map_err(|_| AppSimError::Screenshot {
        detail: "comparison panel count mismatch".to_owned(),
    })?;
    stitch_2x3_comparison_grid(&arr, &dir.join("weather_comparison_grid.png"))
}

fn render_misty_dawn_cockpit(h: &mut VerifyHarness, out: &Path) -> Result<(), AppSimError> {
    spawn_airborne_at(h, &["KEWR"], 34)?;
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Cockpit);
    h.rig.set_show_conformal_hud(true);
    let sun = sun_relative_to_camera(h, OperatorViewportMode::Cockpit, 4.5, 16.0)?;
    let sky = sky_with_preset(sun, WeatherPreset::MistyDawn, WindPreset::Calm, 0.0);
    settle_scenery_and_draw(h, &sky, 35, 16, out)
}

fn render_dusk_hub_weather(h: &mut VerifyHarness, out: &Path) -> Result<(), AppSimError> {
    h.rig.set_show_conformal_hud(false);
    spawn_airborne_at(h, &["KEWR"], 20)?;
    h.rig
        .supervisor_mut()
        .set_viewport_mode(OperatorViewportMode::Chase);
    let sun = sun_relative_to_camera(h, OperatorViewportMode::Chase, 1.5, 18.0)?;
    let sky = sky_with_preset(sun, WeatherPreset::Broken, WindPreset::Moderate, 0.25);
    for _ in 0..35 {
        let cam = h.flight.display_camera(OperatorViewportMode::Chase)?;
        h.rig.invalidate_chart();
        let _ = h
            .rig
            .prepare_frame(&h.gpu.queue, SHOT_SIZE, &h.flight, &cam, &sky, &[])?;
        poll_gpu(&h.gpu)?;
        std::thread::sleep(std::time::Duration::from_millis(25));
    }

    let mut status = h.menu_status();
    let mut wrig = AtmosphereRig::new();
    wrig.set_preset(WeatherPreset::Broken);
    wrig.set_wind(WindPreset::Moderate);
    wrig.set_exposure_ev(0.25);
    status.sky = "DUSK TWILIGHT".to_owned();
    status.atmosphere = wrig.weather_label().to_owned();
    status.wind = wrig.wind_label().to_owned();
    status.exposure = wrig.exposure_label();

    let dummy = HubView::build(&h.menu, &h.catalog, &status, SHOT_SIZE);
    if !h.menu.is_open() {
        let _ = h.menu.handle(MenuInput::Toggle, &dummy, &h.catalog);
    }
    let _ = h
        .menu
        .handle(MenuInput::Tab(HubTab::Flight), &dummy, &h.catalog);
    let view = HubView::build(&h.menu, &h.catalog, &status, SHOT_SIZE);
    h.overlay.render(
        &h.gpu.device,
        &h.gpu.queue,
        OverlayContent::Hub {
            view: &view,
            highlights: h.menu.highlights(),
        },
        SHOT_SIZE,
    )?;
    let mut quads = h.rig.overlay_quads(h.flight.world());
    if let Some(menu) = h.overlay.view() {
        quads.push(OverlayQuad::vector_overlay(ViewportRect::FULL, menu));
    }
    h.composite_to_png(&quads, out)
}
