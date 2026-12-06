//! Headless `1280×720` weather visualization & cockpit windshield verification renderer
//! invoked via `--render-weather-showcase <dir>`.

use std::path::Path;
use std::time::{Duration, Instant};

use sim_core::ControlInputs;
use sim_maplibre::HostGpu;
use sim_navigate::SkyTimeMode;
use sim_render::{
    CompositorPass, CompositorTarget, HeadlessGpu, VectorScenePass, WindshieldWiperMode,
};
use sim_scenario::{OperatorViewportMode, SimTimeScale};
use sim_weather::WeatherPreset;
use tracing::info;

use crate::cockpit_rig::CockpitRig;
use crate::error::AppSimError;
use crate::flight::Flight;
use crate::gallery::{create_target_texture, readback_target_rgba, save_png};
use crate::map_rig::{AvionicsPreset, ScenerySource};
use crate::sky_rig::{SkyRig, wall_clock_utc_s};
use crate::weather_rig::{IcingFailureCase, StartupWeatherConfig, WeatherShowcaseCase};

const SHOT_SIZE: [u32; 2] = [1280, 720];
const SETTLE_MIN_PASSES: u32 = 16;
const SETTLE_MAX_PASSES: u32 = 85;
const SETTLE_QUIET_PASSES: u32 = 18;
const SETTLE_MAX_WALL: Duration = Duration::from_secs(18);
const SETTLE_SLEEP: Duration = Duration::from_millis(12);

struct ShotSpec {
    filename: &'static str,
    cfg: StartupWeatherConfig,
    viewport: OperatorViewportMode,
    instruments: bool,
    hud: bool,
    step_s: f64,
    wiper: Option<(WindshieldWiperMode, bool)>,
    clear_view: Option<bool>,
    defrost: f32,
}

/// Renders all icing failure, windshield optics, thunderstorm, hurricane eye, and Day/Night
/// snow IFR approach & breakout PNGs into `out_dir`, returning the count written.
pub fn render_weather_showcase(out_dir: &Path) -> Result<usize, AppSimError> {
    std::fs::create_dir_all(out_dir).map_err(|err| AppSimError::Screenshot {
        detail: format!("creating {}: {err}", out_dir.display()),
    })?;
    let gpu = pollster::block_on(HeadlessGpu::new())?;
    let host_gpu = HostGpu {
        instance: gpu.instance.clone(),
        adapter: gpu.adapter.clone(),
        device: gpu.device.clone(),
        queue: gpu.queue.clone(),
    };
    let enable_maps = gpu.backend != wgpu::Backend::Gl;
    let scenery = enable_maps.then(ScenerySource::from_environment);
    let hud_pass = pollster::block_on(VectorScenePass::new(&gpu.device))?;
    let surface = crate::world_surface::WorldSurfaceHandle::new();
    let mut rig =
        CockpitRig::new_with_gpu(host_gpu, SHOT_SIZE, scenery, hud_pass, surface.clone())?;
    let compositor = pollster::block_on(CompositorPass::new(
        &gpu.device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ))?;
    let target = create_target_texture(&gpu.device, SHOT_SIZE);
    let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());

    let mut flight = Flight::with_surface(surface.clone())?;
    let shots = build_shot_specs();
    let mut sky = SkyRig::new();
    let mut count = 0_usize;
    for shot in &shots {
        flight.apply_startup_weather(&shot.cfg)?;
        sky.set_mode(shot.cfg.sky_mode.unwrap_or(SkyTimeMode::Noon));
        step_flight(&mut flight, shot.step_s)?;
        if let Some((mode, snap)) = shot.wiper {
            flight.configure_windshield_devices(
                mode,
                shot.clear_view.unwrap_or(shot.cfg.clear_view_screen),
                shot.cfg.rain_repellent,
                shot.defrost,
                snap,
            );
        } else if shot.clear_view.is_some() || shot.defrost > 0.0 {
            flight.configure_windshield_devices(
                shot.cfg.wiper_mode,
                shot.clear_view.unwrap_or(shot.cfg.clear_view_screen),
                shot.cfg.rain_repellent,
                shot.defrost,
                shot.cfg.wiper_mode != WindshieldWiperMode::Off,
            );
        }
        rig.set_avionics_preset(AvionicsPreset::GlassCockpit)?;
        rig.supervisor_mut().set_viewport_mode(shot.viewport);
        rig.set_show_instruments(shot.instruments);
        rig.set_show_conformal_hud(shot.hud);
        settle_and_save(
            &gpu,
            &compositor,
            &target,
            &target_view,
            &mut rig,
            &mut sky,
            &flight,
            &out_dir.join(shot.filename),
        )?;
        info!(file = shot.filename, "rendered weather showcase shot");
        count = count.wrapping_add(1);
    }
    gpu.check_device()?;
    Ok(count)
}

fn step_flight(flight: &mut Flight, total_s: f64) -> Result<(), AppSimError> {
    let steps = (total_s / 0.05).round().max(1.0) as u32;
    let dt = total_s / f64::from(steps);
    for _ in 0..steps {
        flight.advance_by(dt, ControlInputs::default(), SimTimeScale::RealTime)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn settle_and_save(
    gpu: &HeadlessGpu,
    compositor: &CompositorPass,
    target: &wgpu::Texture,
    target_view: &wgpu::TextureView,
    rig: &mut CockpitRig,
    sky_rig: &mut SkyRig,
    flight: &Flight,
    out_path: &Path,
) -> Result<(), AppSimError> {
    let mode = rig.supervisor().viewport_mode();
    let is_cockpit = mode == OperatorViewportMode::Cockpit;
    let camera = flight.display_camera(mode)?;
    let sky = sky_rig.evaluate_for_camera(flight, &camera, wall_clock_utc_s(), is_cockpit);
    let started = Instant::now();
    let mut quiet = 0_u32;
    for pass in 0..SETTLE_MAX_PASSES {
        rig.invalidate_chart();
        let _ = rig.prepare_frame(&gpu.queue, SHOT_SIZE, flight, &camera, &sky, &[])?;
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| AppSimError::Screenshot {
                detail: err.to_string(),
            })?;
        quiet = if rig.maps_need_redraw() {
            0
        } else {
            quiet.saturating_add(1)
        };
        if (pass >= SETTLE_MIN_PASSES && quiet >= SETTLE_QUIET_PASSES)
            || started.elapsed() > SETTLE_MAX_WALL
        {
            break;
        }
        std::thread::sleep(SETTLE_SLEEP);
    }
    let quads = rig.overlay_quads(flight.world());
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("weather showcase composite"),
        });
    compositor.encode(
        &gpu.device,
        &gpu.queue,
        &mut encoder,
        CompositorTarget {
            view: target_view,
            clear: Some(wgpu::Color::BLACK),
            size_px: SHOT_SIZE,
        },
        &quads,
    );
    gpu.queue.submit([encoder.finish()]);
    let rgba = readback_target_rgba(&gpu.device, &gpu.queue, target)?;
    save_png(out_path, SHOT_SIZE, rgba)
}

fn optics_shot(
    filename: &'static str,
    cfg: StartupWeatherConfig,
    wiper: Option<(WindshieldWiperMode, bool)>,
    clear_view: Option<bool>,
    defrost: f32,
) -> ShotSpec {
    ShotSpec {
        filename,
        cfg,
        viewport: OperatorViewportMode::Cockpit,
        instruments: true,
        hud: false,
        step_s: 0.35,
        wiper,
        clear_view,
        defrost,
    }
}

fn build_shot_specs() -> Vec<ShotSpec> {
    let rain = StartupWeatherConfig {
        preset: WeatherPreset::OvercastRain,
        windshield_wetness: 0.92,
        sky_mode: Some(SkyTimeMode::Noon),
        ..StartupWeatherConfig::default()
    };
    let sld = IcingFailureCase::SevereAirframeSld.config();
    let mut specs = vec![
        icing_shot(
            "icing_pitot_static.png",
            IcingFailureCase::PitotStaticBlocked,
            true,
        ),
        icing_shot(
            "icing_pitot_zero.png",
            IcingFailureCase::PitotZeroDrop,
            true,
        ),
        icing_shot(
            "icing_severe_sld.png",
            IcingFailureCase::SevereAirframeSld,
            true,
        ),
        icing_shot(
            "icing_carb_ice.png",
            IcingFailureCase::CarbIcePowerLoss,
            false,
        ),
        icing_shot(
            "icing_icy_runway.png",
            IcingFailureCase::IcyRunwayBraking,
            false,
        ),
        optics_shot(
            "windshield_rain_wiper_off.png",
            rain,
            Some((WindshieldWiperMode::Off, false)),
            Some(false),
            0.0,
        ),
        optics_shot(
            "windshield_rain_wiper_active.png",
            rain,
            Some((WindshieldWiperMode::Slow, true)),
            Some(false),
            0.0,
        ),
        optics_shot(
            "windshield_clear_view_screen.png",
            rain,
            Some((WindshieldWiperMode::Off, false)),
            Some(true),
            0.0,
        ),
        optics_shot(
            "windshield_sld_clear_view.png",
            sld,
            Some((WindshieldWiperMode::Slow, true)),
            Some(true),
            0.55,
        ),
    ];
    specs.extend(build_showcase_shots());
    specs
}

fn build_showcase_shots() -> [ShotSpec; 8] {
    [
        showcase_shot(
            "showcase_distant_thunderstorm_cockpit.png",
            WeatherShowcaseCase::DistantThunderstorm,
            OperatorViewportMode::Cockpit,
            false,
        ),
        showcase_shot(
            "showcase_distant_thunderstorm_external.png",
            WeatherShowcaseCase::DistantThunderstorm,
            OperatorViewportMode::Chase,
            false,
        ),
        showcase_shot(
            "showcase_hurricane_eye_cockpit.png",
            WeatherShowcaseCase::HurricaneEye,
            OperatorViewportMode::Cockpit,
            false,
        ),
        showcase_shot(
            "showcase_hurricane_eye_external.png",
            WeatherShowcaseCase::HurricaneEye,
            OperatorViewportMode::Chase,
            false,
        ),
        showcase_shot(
            "showcase_ifr_day_snow_approach.png",
            WeatherShowcaseCase::IfrDaySnowApproach,
            OperatorViewportMode::Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_day_snow_breakout.png",
            WeatherShowcaseCase::IfrDaySnowBreakout,
            OperatorViewportMode::Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_night_snow_approach.png",
            WeatherShowcaseCase::IfrNightSnowApproach,
            OperatorViewportMode::Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_night_breakout.png",
            WeatherShowcaseCase::IfrNightBreakout,
            OperatorViewportMode::Cockpit,
            true,
        ),
    ]
}

fn icing_shot(filename: &'static str, case: IcingFailureCase, hud: bool) -> ShotSpec {
    let mut cfg = case.config();
    cfg.sky_mode = Some(SkyTimeMode::Noon);
    ShotSpec {
        filename,
        cfg,
        viewport: OperatorViewportMode::Cockpit,
        instruments: true,
        hud,
        step_s: 0.35,
        wiper: None,
        clear_view: None,
        defrost: 0.0,
    }
}

fn showcase_shot(
    filename: &'static str,
    case: WeatherShowcaseCase,
    viewport: OperatorViewportMode,
    hud: bool,
) -> ShotSpec {
    ShotSpec {
        filename,
        cfg: case.config(),
        viewport,
        instruments: viewport == OperatorViewportMode::Cockpit,
        hud,
        step_s: 0.35,
        wiper: None,
        clear_view: None,
        defrost: 0.0,
    }
}
