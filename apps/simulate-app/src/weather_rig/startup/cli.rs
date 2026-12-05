//! CLI parser for `--icing-case`, `--list-icing-cases`, and direct weather/icing start values.

use sim_weather::{CustomWeatherParams, WeatherPreset};

use super::super::render_data::baseline_custom_for_preset;
use super::{IcingFailureCase, StartupWeatherConfig};

/// Action derived from command-line startup weather/icing arguments.
#[derive(Debug, Clone, PartialEq)]
pub enum StartupCliAction {
    /// Print all curated icing-failure cases and exit cleanly.
    ListIcingCases,
    /// Launch the simulator (`Some(cfg)` applies startup overrides cleanly).
    Run(Option<StartupWeatherConfig>),
}

/// Formats `--list-icing-cases` output for stdout.
#[must_use]
pub fn icing_cases_help() -> String {
    let mut out = String::from("Available --icing-case startup scenarios:\n");
    for case in IcingFailureCase::ALL {
        out.push_str(&format!("  {:<22} {}\n", case.slug(), case.summary()));
    }
    out.push_str(
        "\nNumeric overrides (combinable with any --icing-case or --weather-preset):\n  \
         --weather-preset <slug> --oat-c <C> --visibility-m <m>\n  \
         --wing-ice-mm <mm> --prop-ice <0..1> --carb-ice <0..1>\n  \
         --pitot-block <0..1> --static-block <0..1>\n  \
         --windshield-frost <0..1> --windshield-wetness <0..1>\n  \
         --pitot-zero --on-ground\n",
    );
    out
}

/// Parses native CLI flags into [`StartupCliAction`], ignoring unrelated app flags such as
/// `--render-gallery <dir>`.
pub fn parse_startup_args<I: IntoIterator<Item = String>>(
    args: I,
) -> Result<StartupCliAction, String> {
    let mut it = args.into_iter();
    let mut cfg: Option<StartupWeatherConfig> = None;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--list-icing-cases" => return Ok(StartupCliAction::ListIcingCases),
            "--render-gallery" => {
                let _ = it.next();
            }
            "--icing-case" => {
                let name = it.next().ok_or("--icing-case requires a case name")?;
                let case = IcingFailureCase::parse(&name).ok_or_else(|| {
                    format!("unknown --icing-case '{name}'; pass --list-icing-cases to list")
                })?;
                cfg = Some(case.config());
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
    Ok(StartupCliAction::Run(cfg))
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
        "--windshield-wetness" => {
            cfg.get_or_insert_with(StartupWeatherConfig::default)
                .windshield_wetness = (next_f64(it)? as f32).clamp(0.0, 1.0);
        }
        other => return Err(format!("unknown option '{other}'; try --list-icing-cases")),
    }
    Ok(())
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
