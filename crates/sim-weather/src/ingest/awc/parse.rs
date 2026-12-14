//! Thin `sim-atmosphere` and `WeatherError` adapters over `airmass-awc`.

use airmass_awc::{AwcError, AwcPrecipKind};
use sim_atmosphere::PrecipitationKind;

use super::{AwcMetar, AwcWindTempLevel};
use crate::WeatherError;

/// Interprets an AWC `wxString` contraction (`-RA`, `+TSRA`, `FZRA`, `SN`, `FG`, etc.)
/// into `(PrecipitationKind, rate_mm_h, thunderstorm)`.
#[must_use]
pub fn decode_wx_string(wx: &str) -> (PrecipitationKind, f64, bool) {
    let (kind, rate, ts) = airmass_awc::decode_wx_string(wx);
    let mapped = match kind {
        AwcPrecipKind::None => PrecipitationKind::None,
        AwcPrecipKind::Drizzle => PrecipitationKind::Drizzle,
        AwcPrecipKind::Rain => PrecipitationKind::Rain,
        AwcPrecipKind::FreezingDrizzle => PrecipitationKind::FreezingDrizzle,
        AwcPrecipKind::FreezingRain => PrecipitationKind::FreezingRain,
        AwcPrecipKind::Snow => PrecipitationKind::Snow,
        AwcPrecipKind::IcePellets => PrecipitationKind::IcePellets,
        AwcPrecipKind::Hail => PrecipitationKind::Hail,
        AwcPrecipKind::Dust => PrecipitationKind::Dust,
        _ => PrecipitationKind::None,
    };
    (mapped, rate, ts)
}

/// Parses an FD/FB Winds Aloft encoded group (`9900`, `2725-05`, `731960`).
pub fn parse_fd_wind_group(
    group: &str,
    altitude_ft: i32,
) -> Result<AwcWindTempLevel, WeatherError> {
    airmass_awc::parse_fd_wind_group(group, altitude_ft).map_err(map_awc_err)
}

/// Parses a standard ICAO/US METAR/SPECI text string into an [`AwcMetar`].
pub fn parse_raw_metar(raw: &str) -> Result<AwcMetar, WeatherError> {
    airmass_awc::parse_raw_metar(raw).map_err(map_awc_err)
}

fn map_awc_err(err: AwcError) -> WeatherError {
    match err {
        AwcError::Json(detail) => WeatherError::Json(detail),
        AwcError::Parse { kind, detail } => WeatherError::Parse { kind, detail },
        other => WeatherError::Parse {
            kind: "AWC",
            detail: other.to_string(),
        },
    }
}
