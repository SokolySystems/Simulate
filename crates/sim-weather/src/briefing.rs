//! Synthetic ICAO METAR and ATIS weather briefing formatter directly from
//! live 4D [`WeatherWorld`] samples.

use sim_atmosphere::{CloudField, CloudKind, CloudLayerSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime};

use crate::WeatherError;
use crate::world::WeatherWorld;

const KNOTS_PER_M_S: f64 = 1.943_844_492_440_6;
const METRES_PER_SM: f64 = 1_609.344;

/// Formats a live ICAO METAR string for `station_icao` at `(pos, utc)` from `world`.
pub fn synthesize_metar(
    world: &WeatherWorld,
    station_icao: &str,
    pos: &Geodetic,
    utc: UtcTime,
) -> Result<String, WeatherError> {
    let air = world.sample_air(pos, utc)?;
    let layers = world.sample_layers(pos, utc);
    let wind_kt = libm::hypot(air.wind_ned_m_s.x, air.wind_ned_m_s.y) * KNOTS_PER_M_S;
    let gust_kt =
        libm::hypot(air.weather.gust_ned_m_s.x, air.weather.gust_ned_m_s.y) * KNOTS_PER_M_S;
    let wind_str = format_wind(air.wind_ned_m_s.x, air.wind_ned_m_s.y, wind_kt, gust_kt);
    let vis_sm = air.weather.visibility_m / METRES_PER_SM;
    let vis_str = if vis_sm >= 9.9 {
        "10SM".to_owned()
    } else if vis_sm < 1.0 {
        format!("{vis_sm:.2}SM")
    } else {
        format!("{vis_sm:.0}SM")
    };
    let wx_code = format_wx(
        air.weather.precip_kind,
        air.weather.precip_rate_mm_h,
        air.weather.visibility_m,
        air.weather.lightning_flash_rate_per_min,
    );
    let cloud_str = format_clouds(&layers, pos.height_m);
    let t_str = format_icao_temp(air.temperature_k - 273.15);
    let td_str = format_icao_temp(air.weather.dewpoint_k - 273.15);
    let qnh_hpa = air.weather.sea_level_pressure_pa / 100.0;
    let inhg_x100 = (qnh_hpa / 33.863_886_666_7 * 100.0).round() as i32;
    let secs = utc.unix_seconds().rem_euclid(86_400.0) as u32;
    let hh = secs / 3_600;
    let mm = (secs % 3_600) / 60;
    let mut parts = vec![
        station_icao.to_ascii_uppercase(),
        format!("05{hh:02}{mm:02}Z"),
        wind_str,
        vis_str,
    ];
    if let Some(wx) = wx_code {
        parts.push(wx);
    }
    parts.push(cloud_str);
    parts.push(format!("{t_str}/{td_str}"));
    parts.push(format!("A{inhg_x100:04}"));
    parts.push(format!("Q{:04}", qnh_hpa.round() as i32));
    Ok(parts.join(" "))
}

/// Formats a concise ATIS summary string including runway condition code.
pub fn synthesize_atis(
    world: &WeatherWorld,
    station_icao: &str,
    info_letter: char,
    pos: &Geodetic,
    utc: UtcTime,
) -> Result<String, WeatherError> {
    let metar = synthesize_metar(world, station_icao, pos, utc)?;
    let air = world.sample_air(pos, utc)?;
    let rcr = air.weather.runway_condition.rcr_code();
    let da_ft = (air.density_altitude_m() / 0.3048).round() as i32;
    Ok(format!(
        "{station_icao} INFO {info_letter} {metar} RWYCC {rcr} DA {da_ft}FT"
    ))
}

fn format_wind(vn: f64, ve: f64, wind_kt: f64, gust_kt: f64) -> String {
    if wind_kt < 1.5 && gust_kt < 2.0 {
        return "00000KT".to_owned();
    }
    let from_deg = (libm::atan2(-ve, -vn).to_degrees()).rem_euclid(360.0);
    let rounded_dir = (((from_deg / 10.0).round() as i32 * 10) % 360).max(0);
    let dir = if rounded_dir == 0 { 360 } else { rounded_dir };
    let spd = wind_kt.round() as i32;
    if gust_kt >= 3.0 {
        format!(
            "{dir:03}{spd:02}G{:02}KT",
            (wind_kt + gust_kt).round() as i32
        )
    } else {
        format!("{dir:03}{spd:02}KT")
    }
}

fn format_wx(
    kind: PrecipitationKind,
    rate_mm_h: f64,
    vis_m: f64,
    lightning_rate: f64,
) -> Option<String> {
    let prefix = if rate_mm_h >= 12.0 {
        "+"
    } else if rate_mm_h > 0.0 && rate_mm_h < 2.5 {
        "-"
    } else {
        ""
    };
    let ts = if lightning_rate >= 1.0 { "TS" } else { "" };
    match kind {
        PrecipitationKind::None => {
            if !ts.is_empty() {
                Some("TS".to_owned())
            } else if vis_m < 1_000.0 {
                Some("FG".to_owned())
            } else if vis_m < 8_000.0 {
                Some("BR".to_owned())
            } else {
                None
            }
        }
        PrecipitationKind::Drizzle => Some(format!("{prefix}{ts}DZ")),
        PrecipitationKind::Rain => Some(format!("{prefix}{ts}RA")),
        PrecipitationKind::FreezingDrizzle => Some(format!("{prefix}FZDZ")),
        PrecipitationKind::FreezingRain => Some(format!("{prefix}FZRA")),
        PrecipitationKind::Snow => Some(format!("{prefix}SN")),
        PrecipitationKind::SnowPellets | PrecipitationKind::IcePellets => {
            Some(format!("{prefix}PL"))
        }
        PrecipitationKind::Hail => Some(format!("+{ts}GR")),
        PrecipitationKind::Dust => Some("DU".to_owned()),
    }
}

fn format_clouds(layers: &[CloudLayerSample], elev_m: f64) -> String {
    if layers.is_empty() {
        return "CLR".to_owned();
    }
    let mut tokens = Vec::new();
    for l in layers.iter().take(3) {
        let cov = l.layer.coverage;
        let prefix = if cov >= 0.90 {
            "OVC"
        } else if cov >= 0.60 {
            "BKN"
        } else if cov >= 0.35 {
            "SCT"
        } else {
            "FEW"
        };
        let agl_ft =
            ((f64::from(l.layer.base_m) - elev_m).max(100.0) / 0.3048 / 100.0).round() as i32;
        let suffix = match l.layer.kind {
            CloudKind::Convective => "CB",
            _ => "",
        };
        tokens.push(format!("{prefix}{agl_ft:03}{suffix}"));
    }
    tokens.join(" ")
}

fn format_icao_temp(c: f64) -> String {
    let r = c.round() as i32;
    if r < 0 {
        format!("M{:02}", r.abs())
    } else {
        format!("{r:02}")
    }
}
