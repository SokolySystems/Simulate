//! An airport's weather report.

use sim_atmosphere::{AtmosphereField, AtmosphereSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime, egm96_undulation_m};
use sim3x_avionics::earth::FEET_PER_METRE;
use sim3x_avionics::navdata::NavPoint;
use sim3x_avionics::sensed::Metar;

const KNOTS_PER_M_S: f64 = 3_600.0 / 1_852.0;
const METRES_PER_MILE: f64 = 1_609.344;
const PASCALS_PER_INHG: f64 = 3_386.389;
const FREEZING_K: f64 = 273.15;
/// Reports give no better visibility than this, statute miles.
const FARTHEST_SM: f64 = 10.0;
/// Cloud water that hides the sky, kilograms per cubic metre.
const CLOUD_KG_M3: f64 = 2.0e-5;
const CLOUD_STEP_FT: f64 = 500.0;
const CLOUD_TOP_FT: f64 = 12_000.0;
/// Height of the wind mast and the sensors, metres.
const MAST_M: f64 = 10.0;
const CALM_KT: f64 = 3.0;

/// The report of `station` at `utc`, unless its elevation is not known or the air there is.
pub(super) fn observe(
    station: &NavPoint,
    utc: UtcTime,
    air: &dyn AtmosphereField,
) -> Option<Metar> {
    let field_ft = station.elevation_ft?;
    let at = Geodetic::from_degrees(station.at.lat_deg, station.at.lon_deg, 0.0);
    let geoid_m = egm96_undulation_m(at.lat_rad, at.lon_rad);
    let sample = |above_ft: f64| {
        let height_m = geoid_m + MAST_M + (field_ft + above_ft) / FEET_PER_METRE;
        air.sample(&Geodetic { height_m, ..at }, utc).ok()
    };
    let ground = sample(0.0)?;
    let steps = (CLOUD_TOP_FT / CLOUD_STEP_FT) as u32;
    let ceiling_ft = (1..=steps)
        .map(|step| f64::from(step) * CLOUD_STEP_FT)
        .find(|above_ft| {
            sample(*above_ft).is_some_and(|s| s.weather.liquid_water_content_kg_m3 > CLOUD_KG_M3)
        });
    let mut metar = figures(station, &ground, ceiling_ft);
    metar.text = text(&metar, &ground, utc);
    Some(metar)
}

fn figures(station: &NavPoint, ground: &AtmosphereSample, ceiling_ft: Option<f64>) -> Metar {
    let wind = ground.wind_ned_m_s;
    let wind_kt = wind.x.hypot(wind.y) * KNOTS_PER_M_S;
    let gust_kt = wind_kt + ground.weather.gust_ned_m_s.length() * KNOTS_PER_M_S;
    let from_deg = (-wind.y).atan2(-wind.x).to_degrees().rem_euclid(360.0);
    Metar {
        ident: station.ident.clone(),
        at: station.at,
        text: String::new(),
        forecast: String::new(),
        ceiling_ft,
        visibility_sm: Some((ground.weather.visibility_m / METRES_PER_MILE).min(FARTHEST_SM)),
        wind_deg: (wind_kt >= CALM_KT).then_some(from_deg),
        wind_kt,
        gust_kt: (gust_kt > wind_kt + 5.0).then_some(gust_kt),
        altimeter_inhg: Some(ground.weather.sea_level_pressure_pa / PASCALS_PER_INHG),
        temperature_c: Some(ground.temperature_k - FREEZING_K),
        dewpoint_c: Some(ground.weather.dewpoint_k - FREEZING_K),
        age_min: 0.0,
    }
}

/// The report in the code it is sent in.
fn text(metar: &Metar, ground: &AtmosphereSample, utc: UtcTime) -> String {
    let minutes = (utc.unix_seconds() / 60.0).floor() as i64;
    let (day, hour, minute) = (
        day_of_month(minutes.div_euclid(1_440)),
        minutes.div_euclid(60).rem_euclid(24),
        minutes.rem_euclid(60),
    );
    let wind = match metar.wind_deg {
        None => "00000KT".to_owned(),
        Some(from) => {
            let tens = (from / 10.0).round().rem_euclid(36.0) * 10.0;
            let from = if tens == 0.0 { 360.0 } else { tens };
            let gust = metar
                .gust_kt
                .map_or(String::new(), |kt| format!("G{kt:02.0}"));
            format!("{from:03.0}{:02.0}{gust}KT", metar.wind_kt)
        }
    };
    let visibility = metar.visibility_sm.unwrap_or(FARTHEST_SM);
    let visibility = if visibility < 1.0 {
        format!("{}/4SM", (visibility * 4.0).round().max(1.0))
    } else {
        format!("{visibility:.0}SM")
    };
    let falling = match ground.weather.precip_kind {
        _ if ground.weather.precip_rate_mm_h < 0.1 => "",
        PrecipitationKind::None => "",
        PrecipitationKind::Snow => " SN",
        _ if ground.weather.precip_rate_mm_h < 2.5 => " -RA",
        _ if ground.weather.precip_rate_mm_h < 7.6 => " RA",
        _ => " +RA",
    };
    let sky = metar.ceiling_ft.map_or_else(
        || "CLR".to_owned(),
        |feet| format!("OVC{:03.0}", feet / 100.0),
    );
    let degrees = |c: f64| {
        let sign = if c.round() < 0.0 { "M" } else { "" };
        format!("{sign}{:02.0}", c.abs())
    };
    format!(
        "METAR {} {day:02}{hour:02}{minute:02}Z AUTO {wind} {visibility}{falling} {sky} {}/{} A{:04.0}",
        metar.ident,
        degrees(metar.temperature_c.unwrap_or_default()),
        degrees(metar.dewpoint_c.unwrap_or_default()),
        metar.altimeter_inhg.unwrap_or_default() * 100.0,
    )
}

/// The day of the month `days` after the first of January 1970, by the civil calendar.
fn day_of_month(days: i64) -> i64 {
    // Counted from the first of March of the year 0, a leap day ends its year.
    let of_era = (days + 719_468).rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    of_year - (153 * month + 2) / 5 + 1
}
