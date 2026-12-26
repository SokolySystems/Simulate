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
         --vehicle <c172s|c172p|p38g|wp3d|tu-160|tu-95ms|x500>\n  \
         --sky-mode <auto|noon|dawn|dusk|night> --wiper <off|int|slow|fast>\n  \
         --clear-view --rain-repellent --render-weather-showcase <dir>\n  \
         --render-hurricane-mission <dir> (MP4 of a run through the eye, honours --vehicle)\n\n\
         Numeric overrides:\n  \
         --live-wx (fetch nearby AWC METARs) --weather-preset <slug> --oat-c <C> --visibility-m <m>\n  \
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
    let mut live = false;
    while let Some(arg) = it.next() {
        if skip_external_app_flag(arg.as_str(), &mut it) {
            continue;
        }
        match arg.as_str() {
            "--list-icing-cases" | "--list-weather-showcases" => {
                return Ok(StartupCliAction::ListCases(icing_cases_help()));
            }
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
            "--live-wx" => live = true,
            "--weather-preset" => {
                let name = it.next().ok_or("--weather-preset requires a preset name")?;
                let target = cfg.get_or_insert_with(StartupWeatherConfig::default);
                set_preset(target, parse_weather_preset(&name)?);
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
    if live {
        cfg.get_or_insert_with(StartupWeatherConfig::default)
            .live_wx = true;
    }
    Ok(StartupCliAction::Run(cfg.map(Box::new)))
}

fn skip_external_app_flag(arg: &str, it: &mut impl Iterator<Item = String>) -> bool {
    match arg {
        "--render-gallery"
        | "--render-weather-showcase"
        | "--render-hurricane-mission"
        | "--render-flock-showcase"
        | "--render-flock-videos"
        | "--demo"
        | "--scenario"
        | "--sky"
        | "--panel-tcp"
        | "--gdl90-target"
        | "--panel-auth-seed-hex"
        | "--panel-key-slot"
        | "--pilotage-bridge" => {
            let _ = it.next();
            true
        }
        // An address may follow `--remote-control`; without leading dashes it is passed over.
        "--panel-bridge" | "--no-panel-bridge" | "--panel-auto-ap" | "--flock-demo"
        | "--remote-control" => true,
        _ => {
            arg.starts_with("--demo=")
                || arg.starts_with("--scenario=")
                || arg.starts_with("--sky=")
                || arg.starts_with("--flock-demo=")
                || arg.starts_with("--remote-control=")
                || arg.starts_with("--pilotage-bridge=")
        }
    }
}

fn set_preset(target: &mut StartupWeatherConfig, preset: WeatherPreset) {
    target.preset = preset;
    if preset != WeatherPreset::Custom {
        target.custom = None;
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

#[cfg(test)]
mod tests {
    use super::{StartupCliAction, parse_startup_args};

    #[test]
    fn skips_demo_and_panel_bridge_flags() {
        let args = [
            "--demo=hudson",
            "--scenario=ny-class-b",
            "--panel-bridge",
            "--sky",
            "noon",
            "--panel-tcp",
            "0.0.0.0:4500",
        ]
        .into_iter()
        .map(str::to_owned);
        assert_eq!(parse_startup_args(args), Ok(StartupCliAction::Run(None)));
    }

    #[test]
    fn skips_remote_control_flags() {
        for args in [
            &["--remote-control"][..],
            &["--remote-control", "127.0.0.1:46000"],
            &["--remote-control=127.0.0.1:46000", "--sky", "noon"],
            &["--remote-control", "--pilotage-bridge", "127.0.0.1:45990"],
            &["--pilotage-bridge=127.0.0.1:45990"],
        ] {
            let parsed = parse_startup_args(args.iter().map(|&arg| arg.to_owned()));
            assert_eq!(parsed, Ok(StartupCliAction::Run(None)), "{args:?}");
        }
    }
}
