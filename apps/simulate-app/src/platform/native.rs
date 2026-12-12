use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use tracing::{error, info, warn};
use winit::event_loop::{EventLoop, EventLoopProxy};
use winit::window::{Window, WindowAttributes};

use crate::app::{AppEvent, FlightApp, GpuReady};
use crate::gallery;
use crate::weather_rig::{StartupCliAction, parse_startup_args};
use crate::weather_showcase;

/// Whether the host browser should use handheld budgets and controls (always `false` natively).
#[must_use]
pub const fn is_handheld_browser() -> bool {
    false
}

/// Runs the app until its window closes (or renders a headless gallery when `--render-gallery <dir>` is passed).
pub fn run() -> ExitCode {
    let logs = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
            tracing_subscriber::EnvFilter::new("info,wgpu_core=warn,wgpu_hal=warn")
        }),
    );
    if std::env::args().any(|arg| arg == "--check-scene") {
        logs.with_writer(std::io::stderr).init();
    } else {
        logs.init();
    }
    if let Some(dir) = parse_flag_path("--render-gallery") {
        return match gallery::render_gallery(&dir) {
            Ok(count) => {
                info!(count, dir = %dir.display(), "rendered headless screenshot gallery");
                ExitCode::SUCCESS
            }
            Err(err) => {
                error!(error = %err, source = ?std::error::Error::source(&err), "gallery render failed");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(dir) = parse_flag_path("--render-weather-showcase") {
        return match weather_showcase::render_weather_showcase(&dir) {
            Ok(count) => {
                info!(count, dir = %dir.display(), "rendered headless weather showcase");
                ExitCode::SUCCESS
            }
            Err(err) => {
                error!(error = %err, source = ?std::error::Error::source(&err), "weather showcase render failed");
                ExitCode::FAILURE
            }
        };
    }
    let startup_weather = match parse_startup_args(std::env::args().skip(1)) {
        Ok(StartupCliAction::ListCases(help)) => {
            if let Err(err) =
                std::io::Write::write_all(&mut std::io::stdout().lock(), help.as_bytes())
            {
                error!("{err}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        Ok(StartupCliAction::Run(cfg)) => cfg.map(|boxed| *boxed),
        Err(msg) => {
            error!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    let scene = match prepare_scene(startup_weather.as_ref()) {
        Ok(Some((_, true))) => return ExitCode::SUCCESS,
        Ok(scene) => scene,
        Err(err) => {
            error!(%err, source = ?std::error::Error::source(&err), "scene launch rejected");
            return ExitCode::FAILURE;
        }
    };
    run_window(scene.map(|(prepared, _)| prepared), startup_weather)
}

fn run_window(
    scene: Option<GroundFlight>,
    startup_weather: Option<crate::weather_rig::StartupWeatherConfig>,
) -> ExitCode {
    let event_loop = match EventLoop::<AppEvent>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(err) => {
            error!(%err, "creating the event loop failed");
            return ExitCode::FAILURE;
        }
    };
    let proxy = event_loop.create_proxy();
    let started = if let Some((flight, view)) = scene {
        FlightApp::new_in_scene(
            proxy,
            Host,
            flight,
            view,
            startup_weather.and_then(|s| s.sky_mode),
        )
    } else {
        FlightApp::new_with_startup_weather(proxy, Host, startup_weather)
    };
    let mut app = match started {
        Ok(app) => app,
        Err(err) => {
            error!(%err, "starting the flight simulation failed");
            return ExitCode::FAILURE;
        }
    };
    match event_loop.run_app(&mut app) {
        Ok(()) if app.failed() => ExitCode::FAILURE,
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            error!(%err, "the event loop stopped with an error");
            ExitCode::FAILURE
        }
    }
}

type GroundFlight = (crate::flight::Flight, sim_scenario::OperatorViewportMode);

fn prepare_scene(
    weather: Option<&crate::weather_rig::StartupWeatherConfig>,
) -> Result<Option<(GroundFlight, bool)>, crate::error::AppSimError> {
    use crate::flight::scene::SceneRequest;
    let Some(request) = SceneRequest::parse(std::env::args().skip(1))? else {
        return Ok(None);
    };
    if weather.is_some_and(|w| w.vehicle.is_some() || w.spawn.is_some() || w.on_ground) {
        return Err(crate::error::AppSimError::NpcScript {
            detail: "use the scene to specify the vehicle and ground position".to_owned(),
        });
    }
    let (mut flight, view) = request.load_into(crate::flight::Flight::new()?)?;
    if let Some(cfg) = weather {
        flight.seed_startup_weather(cfg);
    }
    Ok(Some(((flight, view), request.check)))
}

/// Where the app is shown: on desktop, always its own window.
#[derive(Debug, Clone, Copy, Default)]
pub struct Host;

impl Host {
    /// The app has its first frame to draw; the desktop window needs no word of it.
    pub fn startup_done(&self) {}

    /// A failure the log already carries; the desktop has no other place for it.
    pub fn report_failure(&self, _what: &str, _err: &dyn std::error::Error) {}

    /// A line of diagnostics the log already carries; the desktop has no other place for it.
    pub fn diagnostics(&self, _line: &str, _detail: &str) {}

    /// The desktop window shows its status in its title alone.
    pub const fn shows_status(&self) -> bool {
        false
    }

    /// The desktop window has no status lines; its title carries the status.
    pub fn set_status(&self, _lines: &[String]) {}

    /// The desktop has no page around its window, so no page map.
    pub fn page_map_surface(
        &self,
        _renderer: &sim_render::Renderer,
    ) -> Option<sim_render::PanelSurface> {
        None
    }

    /// The desktop docks its instruments over the window view.
    pub fn page_panels(
        &self,
        _renderer: &sim_render::Renderer,
    ) -> Option<crate::app::page_panels::PagePanels> {
        None
    }

    /// Shows `title` on the window.
    pub fn set_title(&self, window: &Window, title: &str) {
        window.set_title(title);
    }

    /// Window settings for desktop.
    pub fn window_attributes(&self) -> WindowAttributes {
        Window::default_attributes()
            .with_title("Simulate")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
    }
}

/// Creates the renderer for `window` and posts it back to the event loop; the desktop
/// `_host` has no progress surface to keep informed meanwhile.
pub fn spawn_renderer(window: Arc<Window>, proxy: EventLoopProxy<AppEvent>, _host: &Host) {
    let size = window.inner_size();
    let gpu = pollster::block_on(GpuReady::new(window, size.width, size.height));
    if proxy
        .send_event(AppEvent::RendererReady(Box::new(gpu)))
        .is_err()
    {
        error!("event loop closed before the renderer was ready");
    }
}

fn parse_flag_path(flag: &str) -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == flag {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

/// Reads an optional BYOK Google Photorealistic 3D Tiles API key from `SIMULATE_GOOGLE_3DTILES_KEY`.
///
/// The returned secret stays strictly in process memory, zeroized on drop, and never written to disk.
#[must_use]
pub fn google_3dtiles_key_from_env() -> Option<sim_maplibre::SecretString> {
    let raw = std::env::var("SIMULATE_GOOGLE_3DTILES_KEY").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(sim_maplibre::SecretString::new(trimmed))
    }
}

/// Reads trimmed text from the OS clipboard into a zeroized [`sim_maplibre::SecretString`] without logging it.
#[must_use]
pub fn read_clipboard_secret() -> Option<sim_maplibre::SecretString> {
    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[("pbpaste", &[])];
    #[cfg(target_os = "linux")]
    let candidates: &[(&str, &[&str])] = &[
        ("wl-paste", &["-n"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
    ];
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] =
        &[("powershell", &["-NoProfile", "-Command", "Get-Clipboard"])];
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let candidates: &[(&str, &[&str])] = &[];

    for (cmd, args) in candidates {
        let Ok(output) = std::process::Command::new(cmd).args(*args).output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        if let Ok(text) = std::str::from_utf8(&output.stdout) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(sim_maplibre::SecretString::new(trimmed));
            }
        }
    }
    None
}

/// Built-in NY Skyline demo viewpoints selectable via `--demo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchDemo {
    /// Offshore over Lower NY Bay looking north across the full Verrazzano-Narrows Bridge panorama.
    NyVzBridge,
    /// Passing the Statue of Liberty northbound up the Hudson River SFRA toward Midtown.
    NyLiberty,
}

impl LaunchDemo {
    /// Initial `(lat_deg, lon_deg, alt_msl_m, true_heading_deg)` airborne pose for this demo.
    #[must_use]
    pub const fn airborne_pose(self) -> (f64, f64, f64, f64) {
        match self {
            Self::NyVzBridge => (40.5800, -74.0460, 260.0, 3.0),
            Self::NyLiberty => (40.6845, -74.0365, 335.0, 20.0),
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ny-vz" | "vz" | "vz-bridge" | "verrazzano" => Some(Self::NyVzBridge),
            "ny-liberty" | "liberty" | "hudson" | "ny-skyline" => Some(Self::NyLiberty),
            _ => None,
        }
    }
}

/// Optional CLI launch overrides parsed on native desktop runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Airborne NY demo spawn location requested via `--demo`.
    pub demo: Option<LaunchDemo>,
    /// Sky lighting mode override requested via `--sky`.
    pub sky: Option<sim_navigate::SkyTimeMode>,
}

/// Parses `--demo` and `--sky` CLI arguments from the current process invocation.
#[must_use]
pub fn launch_options() -> LaunchOptions {
    parse_launch_options(std::env::args().skip(1))
}

fn parse_launch_options<I>(args: I) -> LaunchOptions
where
    I: IntoIterator<Item = String>,
{
    let mut out = LaunchOptions::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if let Some(val) = arg.strip_prefix("--demo=") {
            apply_demo_arg(&mut out, val);
        } else if arg == "--demo"
            && let Some(val) = iter.next()
        {
            apply_demo_arg(&mut out, &val);
        } else if let Some(val) = arg.strip_prefix("--sky=") {
            out.sky = parse_sky_mode(val);
        } else if arg == "--sky"
            && let Some(val) = iter.next()
        {
            out.sky = parse_sky_mode(&val);
        }
    }
    out
}

fn apply_demo_arg(out: &mut LaunchOptions, raw: &str) {
    match LaunchDemo::parse(raw) {
        Some(demo) => out.demo = Some(demo),
        None => warn!(
            demo = raw,
            "unknown --demo value; expected ny-vz or ny-liberty"
        ),
    }
}

fn parse_sky_mode(raw: &str) -> Option<sim_navigate::SkyTimeMode> {
    use sim_navigate::SkyTimeMode;
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(SkyTimeMode::Auto),
        "live" | "utc" => Some(SkyTimeMode::LiveUtc),
        "dawn" => Some(SkyTimeMode::Dawn),
        "noon" | "day" => Some(SkyTimeMode::Noon),
        "dusk" => Some(SkyTimeMode::Dusk),
        "night" => Some(SkyTimeMode::Night),
        other => {
            warn!(sky = other, "unknown --sky mode; ignoring");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LaunchDemo, LaunchOptions, parse_launch_options};
    use sim_navigate::SkyTimeMode;

    #[test]
    fn parses_ny_demo_and_sky_flags() {
        let vz = parse_launch_options(["--demo".to_owned(), "ny-vz".to_owned()]);
        assert_eq!(
            vz,
            LaunchOptions {
                demo: Some(LaunchDemo::NyVzBridge),
                sky: None,
            }
        );
        let liberty = parse_launch_options([
            "--demo=ny-liberty".to_owned(),
            "--sky".to_owned(),
            "dusk".to_owned(),
        ]);
        assert_eq!(
            liberty,
            LaunchOptions {
                demo: Some(LaunchDemo::NyLiberty),
                sky: Some(SkyTimeMode::Dusk),
            }
        );
    }
}
