//! CLI parser for `--icing-case`, `--weather-showcase`, `--sky-mode`, `--wiper`,
//! `--clear-view`, `--rain-repellent`, and direct weather/icing start values.

use sim_navigate::SkyTimeMode;
use sim_render::WindshieldWiperMode;
use sim_weather::{CustomWeatherParams, WeatherPreset};

use super::super::render_data::baseline_custom_for_preset;
use super::{IcingFailureCase, StartupWeatherConfig, WeatherShowcaseCase};

/// Action derived from command-line startup weather/icing arguments.
#[derive(Debug, Clone, PartialEq)]
pub enum StartupCliAction {
    /// Print all curated icing-failure and weather showcase cases and exit cleanly.
    ListCases(String),
    /// Launch the simulator (`Some(cfg)` applies startup overrides cleanly).
    Run(Option<Box<StartupWeatherConfig>>),
}

/// Formats `--list-icing-cases` / `--list-weather-showcases` output for stdout.
#[must_use]
pub fn icing_cases_help() -> String {
    let mut out = String::from("Available --icing-case startup scenarios:\n");
    for case in IcingFailureCase::ALL {
        out.push_str(&format!("  {:<22} {}\n", case.slug(), case.summary()));
    }
    out.push_str("\nAvailable --weather-showcase startup scenarios:\n");
    for sc in WeatherShowcaseCase::ALL {
        out.push_str(&format!("  {:<24} {}\n", sc.slug(), sc.summary()));
    }
    out.push_str(
        "\nWindshield, aircraft & time-of-day flags (combinable with any preset/case/showcase):\n  \
         --scene FILE [--player ID] [--check-scene] (parked_geodetic fleet)\n  \
         --vehicle <c172s|c172p|p38g|tu-160|tu-95ms|x500>\n  \
         --sky-mode <auto|noon|dawn|dusk|night> --wiper <off|int|slow|fast>\n  \
         --clear-view --rain-repellent --render-weather-showcase <dir>\n\n\
         Numeric overrides:\n  \
         --weather-preset <slug> --oat-c <C> --visibility-m <m>\n  \
         --wing-ice-mm <mm> --prop-ice <0..1> --carb-ice <0..1>\n  \
         --pitot-block <0..1> --static-block <0..1>\n  \
         --windshield-frost <0..1> --windshield-glaze <0..1> --windshield-wetness <0..1>\n  \
         --pitot-zero --on-ground\n",
    );
    out
}

/// Parses native CLI flags into [`StartupCliAction`], ignoring unrelated app flags such as
/// `--render-gallery <dir>` or `--render-weather-showcase <dir>`.
pub fn parse_startup_args<I: IntoIterator<Item = String>>(
    args: I,
) -> Result<StartupCliAction, String> {
    let mut it = args.into_iter();
    let mut cfg: Option<StartupWeatherConfig> = None;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--list-icing-cases" | "--list-weather-showcases" => {
                return Ok(StartupCliAction::ListCases(icing_cases_help()));
            }
            _ if skip_app_arg(&arg, &mut it) => {}
            "--icing-case" => {
                let name = it.next().ok_or("--icing-case requires a case name")?;
                let case = IcingFailureCase::parse(&name).ok_or_else(|| {
                    format!("unknown --icing-case '{name}'; pass --list-icing-cases to list")
                })?;
                cfg = Some(case.config());
            }
            "--weather-showcase" => {
                let name = it.next().ok_or("--weather-showcase requires a case name")?;
                let sc = WeatherShowcaseCase::parse(&name).ok_or_else(|| {
                    format!("unknown --weather-showcase '{name}'; pass --list-weather-showcases")
                })?;
                cfg = Some(sc.config());
            }
            "--weather-preset" => {
                let name = it.next().ok_or("--weather-preset requires a preset name")?;
                let preset = parse_weather_preset(&name)?;
                let target = cfg.get_or_insert_with(StartupWeatherConfig::default);
                target.preset = preset;
                if preset != WeatherPreset::Custom {
                    target.custom = None;
                }
            }
            "--sky-mode" => {
                let raw = it.next().ok_or("--sky-mode requires a value")?;
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .sky_mode = Some(parse_sky_mode(&raw)?);
            }
            "--vehicle" => {
                let raw = it.next().ok_or("--vehicle requires a vehicle id")?;
                let vehicle = super::StartupVehicle::parse(&raw)
                    .ok_or_else(|| format!("unknown --vehicle '{raw}'"))?;
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .vehicle = Some(vehicle);
            }
            "--wiper" => {
                let raw = it.next().ok_or("--wiper requires a mode")?;
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .wiper_mode = parse_wiper_mode(&raw)?;
            }
            "--clear-view" => {
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .clear_view_screen = true;
            }
            "--rain-repellent" => {
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .rain_repellent = true;
            }
            "--pitot-zero" => {
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .latch_pitot_zero = true;
            }
            "--on-ground" => {
                cfg.get_or_insert_with(StartupWeatherConfig::default)
                    .on_ground = true;
            }
            _ if arg.starts_with("--") => {
                apply_numeric_flag(arg.as_str(), &mut it, &mut cfg)?;
            }
            _ => {}
        }
    }
    Ok(StartupCliAction::Run(cfg.map(Box::new)))
}

// Leave scene selection and missing-value errors to the owning app parser.
fn skip_app_arg(arg: &str, args: &mut impl Iterator<Item = String>) -> bool {
    match arg {
        "--check-scene" => true,
        "--scene"
        | "--player"
        | "--sky"
        | "--demo"
        | "--render-gallery"
        | "--render-weather-showcase" => {
            let _value = args.next();
            true
        }
        _ => ["--scene=", "--player=", "--sky=", "--demo="]
            .iter()
            .any(|prefix| arg.starts_with(prefix)),
    }
}

fn ensure_custom(cfg: &mut Option<StartupWeatherConfig>) -> &mut CustomWeatherParams {
    let target = cfg.get_or_insert_with(StartupWeatherConfig::default);
    if target.custom.is_none() {
        target.custom = Some(baseline_custom_for_preset(
            target.preset,
            CustomWeatherParams::default(),
        ));
    }
    target.preset = WeatherPreset::Custom;
    target
        .custom
        .get_or_insert_with(CustomWeatherParams::default)
}

fn apply_numeric_flag(
    flag: &str,
    it: &mut impl Iterator<Item = String>,
    cfg: &mut Option<StartupWeatherConfig>,
) -> Result<(), String> {
    let next_f64 = |it: &mut dyn Iterator<Item = String>| -> Result<f64, String> {
        let raw = it
            .next()
            .ok_or_else(|| format!("{flag} requires a value"))?;
        raw.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("invalid finite number for {flag}: '{raw}'"))
    };
    match flag {
        "--oat-c" => ensure_custom(cfg).surface_temp_c = next_f64(it)?.clamp(-40.0, 50.0),
        "--visibility-m" => ensure_custom(cfg).visibility_m = next_f64(it)?.clamp(50.0, 100_000.0),
        "--wing-ice-mm" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .wing_ice_thickness_mm = next_f64(it)?.clamp(0.0, 60.0);
        }
        "--prop-ice" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .prop_ice_norm = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--carb-ice" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .carb_ice_fraction = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--pitot-block" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .pitot_blockage = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--static-block" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .static_blockage = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--windshield-frost" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .windshield_frost = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--windshield-glaze" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .icing_seed
                .windshield_glaze = next_f64(it)?.clamp(0.0, 1.0);
        }
        "--windshield-wetness" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .windshield_wetness = (next_f64(it)? as f32).clamp(0.0, 1.0);
        }
        other => return Err(format!("unknown option '{other}'; try --list-icing-cases")),
    }
    Ok(())
}

fn parse_sky_mode(raw: &str) -> Result<SkyTimeMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(SkyTimeMode::Auto),
        "live" | "utc" => Ok(SkyTimeMode::LiveUtc),
        "dawn" => Ok(SkyTimeMode::Dawn),
        "noon" | "day" => Ok(SkyTimeMode::Noon),
        "dusk" | "sunset" => Ok(SkyTimeMode::Dusk),
        "night" => Ok(SkyTimeMode::Night),
        _ => Err(format!("unknown --sky-mode '{raw}'")),
    }
}

fn parse_wiper_mode(raw: &str) -> Result<WindshieldWiperMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" => Ok(WindshieldWiperMode::Off),
        "int" | "intermittent" => Ok(WindshieldWiperMode::Intermittent),
        "slow" => Ok(WindshieldWiperMode::Slow),
        "fast" | "high" => Ok(WindshieldWiperMode::Fast),
        _ => Err(format!("unknown --wiper mode '{raw}'")),
    }
}

fn parse_weather_preset(raw: &str) -> Result<WeatherPreset, String> {
    let key = raw.trim().to_ascii_lowercase().replace('_', "-");
    match key.as_str() {
        "clear-isa" | "clear" => Ok(WeatherPreset::ClearIsa),
        "fair-cumulus" | "fair" => Ok(WeatherPreset::FairWeatherCumulus),
        "haze" | "high-pressure-haze" => Ok(WeatherPreset::HighPressureHaze),
        "crosswind" | "crosswind-gusts" => Ok(WeatherPreset::CrosswindGusts),
        "overcast-rain" | "rain" => Ok(WeatherPreset::OvercastRain),
        "low-ifr-fog" | "fog" => Ok(WeatherPreset::LowIfrFog),
        "winter-icing" | "icing" => Ok(WeatherPreset::WinterIcing),
        "thunderstorm-squall" | "thunderstorm" | "squall" => Ok(WeatherPreset::ThunderstormSquall),
        "hurricane-eyewall" | "hurricane" => Ok(WeatherPreset::HurricaneEyewall),
        "live-synthetic-feed" | "synthetic" => Ok(WeatherPreset::LiveSyntheticFeed),
        "custom" => Ok(WeatherPreset::Custom),
        _ => Err(format!("unknown weather preset '{raw}'")),
    }
}
