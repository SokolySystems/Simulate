//! The airports' weather reports and forecasts.

use sim_atmosphere::{AtmosphereSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime, egm96_undulation_m};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};
use sim3x_avionics::sensed::{Forecast, Metar};

use super::Air;
use super::scan::CLOUD_KG_M3;

/// Airports that are heard.
const STATIONS: usize = 24;
/// An airport with a runway this long reports its weather, as one with a tower does.
const REPORTING_RUNWAY_FT: f64 = 4_800.0;

const KNOTS_PER_M_S: f64 = 3_600.0 / 1_852.0;
const METRES_PER_MILE: f64 = 1_609.344;
const PASCALS_PER_INHG: f64 = 3_386.389;
pub(super) const FREEZING_K: f64 = 273.15;
/// Reports give no better visibility than this, statute miles.
const FARTHEST_SM: f64 = 10.0;
const CLOUD_STEP_FT: f64 = 500.0;
const CLOUD_TOP_FT: f64 = 12_000.0;
/// Height of the wind mast and the sensors, metres.
pub(super) const MAST_M: f64 = 10.0;
const CALM_KT: f64 = 3.0;

/// The airports about `at` that report their weather.
pub(super) fn stations(at: LatLon, db: &dyn NavDb) -> Vec<NavPoint> {
    let long = |feet: f64| feet >= REPORTING_RUNWAY_FT;
    db.nearest(PointKind::Airport, at, STATIONS * 4)
        .into_iter()
        .filter(|field| field.towered || field.longest_runway_ft.is_some_and(long))
        .take(STATIONS)
        .collect()
}

/// The reports partly received.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Reports {
    pub(super) of: Vec<Metar>,
    stations: Vec<NavPoint>,
}

impl Reports {
    pub(super) const fn of(stations: Vec<NavPoint>) -> Self {
        Self {
            of: Vec::new(),
            stations,
        }
    }

    /// Receives one piece, and says whether it was the last.
    pub(super) fn receive(&mut self, air: Air<'_>) -> bool {
        if let Some(station) = self.stations.pop() {
            self.of
                .extend(observe(&station, air).map(|(metar, _)| metar));
        }
        self.stations.is_empty()
    }
}

/// The forecasts partly received.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Forecasts {
    pub(super) of: Vec<Forecast>,
    stations: Vec<NavPoint>,
}

impl Forecasts {
    pub(super) const fn of(stations: Vec<NavPoint>) -> Self {
        Self {
            of: Vec::new(),
            stations,
        }
    }

    /// Receives one piece, and says whether it was the last.
    pub(super) fn receive(&mut self, air: Air<'_>) -> bool {
        if let Some(station) = self.stations.pop() {
            let seen = observe(&station, air);
            self.of.extend(seen.map(|(metar, ground)| Forecast {
                text: forecast(&metar, &ground, air.utc),
                ident: metar.ident,
                age_min: 0.0,
            }));
        }
        self.stations.is_empty()
    }
}

/// The report of `station` and the air it was made of, unless its elevation is not known or
/// the air there is.
fn observe(station: &NavPoint, air: Air<'_>) -> Option<(Metar, AtmosphereSample)> {
    let field_ft = station.elevation_ft?;
    let at = Geodetic::from_degrees(station.at.lat_deg, station.at.lon_deg, 0.0);
    let geoid_m = egm96_undulation_m(at.lat_rad, at.lon_rad);
    let sample = |above_ft: f64| {
        let height_m = geoid_m + MAST_M + (field_ft + above_ft) / FEET_PER_METRE;
        air.field.sample(&Geodetic { height_m, ..at }, air.utc).ok()
    };
    let ground = sample(0.0)?;
    let steps = (CLOUD_TOP_FT / CLOUD_STEP_FT) as u32;
    let ceiling_ft = (1..=steps)
        .map(|step| f64::from(step) * CLOUD_STEP_FT)
        .find(|above_ft| {
            sample(*above_ft).is_some_and(|s| s.weather.liquid_water_content_kg_m3 > CLOUD_KG_M3)
        });
    let mut metar = figures(station, &ground, ceiling_ft);
    metar.text = text(&metar, &ground, air.utc);
    Some((metar, ground))
}

/// Where the wind comes from, true degrees, and its speed, knots.
pub(super) fn wind_of(sample: &AtmosphereSample) -> (f64, f64) {
    let wind = sample.wind_ned_m_s;
    let from_deg = (-wind.y).atan2(-wind.x).to_degrees().rem_euclid(360.0);
    (from_deg, wind.x.hypot(wind.y) * KNOTS_PER_M_S)
}

fn figures(station: &NavPoint, ground: &AtmosphereSample, ceiling_ft: Option<f64>) -> Metar {
    let (from_deg, wind_kt) = wind_of(ground);
    let gust_kt = wind_kt + ground.weather.gust_ned_m_s.length() * KNOTS_PER_M_S;
    Metar {
        ident: station.ident.clone(),
        at: station.at,
        text: String::new(),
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

/// Minutes since 1970, and the day of the month, the hour and the minute they are.
fn clock(utc: UtcTime) -> (i64, [i64; 3]) {
    let minutes = (utc.unix_seconds() / 60.0).floor() as i64;
    let parts = [
        day_of_month(minutes.div_euclid(1_440)),
        minutes.div_euclid(60).rem_euclid(24),
        minutes.rem_euclid(60),
    ];
    (minutes, parts)
}

/// The report in the code it is sent in.
fn text(metar: &Metar, ground: &AtmosphereSample, utc: UtcTime) -> String {
    let (_, [day, hour, minute]) = clock(utc);
    let visibility = metar.visibility_sm.unwrap_or(FARTHEST_SM);
    let degrees = |c: f64| {
        let sign = if c.round() < 0.0 { "M" } else { "" };
        format!("{sign}{:02.0}", c.abs())
    };
    format!(
        "METAR {} {day:02}{hour:02}{minute:02}Z AUTO {} {}{} {} {}/{} A{:04.0}",
        metar.ident,
        wind(metar),
        miles(visibility),
        falling(ground),
        sky(metar, "CLR"),
        degrees(metar.temperature_c.unwrap_or_default()),
        degrees(metar.dewpoint_c.unwrap_or_default()),
        metar.altimeter_inhg.unwrap_or_default() * 100.0,
    )
}

/// The forecast for a day on which the weather stays as it is, in the code it is sent in.
fn forecast(metar: &Metar, ground: &AtmosphereSample, utc: UtcTime) -> String {
    let (minutes, [day, hour, minute]) = clock(utc);
    let tomorrow = day_of_month(minutes.div_euclid(1_440) + 1);
    let visibility = metar.visibility_sm.unwrap_or(FARTHEST_SM);
    let visibility = if visibility > 6.0 {
        "P6SM".to_owned()
    } else {
        miles(visibility)
    };
    format!(
        "TAF {} {day:02}{hour:02}{minute:02}Z {day:02}{hour:02}/{tomorrow:02}{hour:02} {} {visibility}{} {}",
        metar.ident,
        wind(metar),
        falling(ground),
        sky(metar, "SKC"),
    )
}

fn wind(metar: &Metar) -> String {
    let Some(from) = metar.wind_deg else {
        return "00000KT".to_owned();
    };
    let tens = (from / 10.0).round().rem_euclid(36.0) * 10.0;
    let from = if tens == 0.0 { 360.0 } else { tens };
    let gust = metar.gust_kt.map(|kt| format!("G{kt:02.0}"));
    format!(
        "{from:03.0}{:02.0}{}KT",
        metar.wind_kt,
        gust.unwrap_or_default()
    )
}

fn miles(visibility: f64) -> String {
    match (visibility * 4.0).round() {
        ..=1.0 => "1/4SM".to_owned(),
        2.0 => "1/2SM".to_owned(),
        3.0 => "3/4SM".to_owned(),
        _ => format!("{visibility:.0}SM"),
    }
}

fn falling(ground: &AtmosphereSample) -> &'static str {
    let rate = ground.weather.precip_rate_mm_h;
    match ground.weather.precip_kind {
        _ if rate < 0.1 => "",
        PrecipitationKind::None => "",
        PrecipitationKind::Snow => " SN",
        _ if rate < 2.5 => " -RA",
        _ if rate < 7.6 => " RA",
        _ => " +RA",
    }
}

fn sky(metar: &Metar, clear: &str) -> String {
    metar.ceiling_ft.map_or_else(
        || clear.to_owned(),
        |feet| format!("OVC{:03.0}", feet / 100.0),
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
