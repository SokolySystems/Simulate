//! TAF forecast fallback and advected NEXRAD [`StormCellReport`] assimilation.

use sim_atmosphere::{CloudKind, CloudLayerSample, CloudSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime};

use super::{MetarAssimilation, awc_cloud_to_layer, horizontal_distance_m, wind_ned_from_dir_kt};
use crate::ingest::awc::{AwcMetar, AwcTaf, AwcTafForecast, decode_wx_string, parse_visib_m};
use crate::ingest::nexrad::StormCellReport;
use crate::thermo::precip_rate_from_dbz;

const METAR_STALE_AFTER_S: i64 = 3_600;
const STATION_RADIUS_M: f64 = 90_000.0;

/// Picks an active TAF forecast for `pos` at `utc` when no fresh METAR covers that airport.
#[must_use]
pub fn assimilate_tafs(
    tafs: &[AwcTaf],
    metars: &[AwcMetar],
    pos: &Geodetic,
    utc: UtcTime,
) -> Option<MetarAssimilation> {
    let t_s = utc.unix_seconds().round() as i64;
    let mut best: Option<(f64, &AwcTaf, &AwcTafForecast)> = None;
    for taf in tafs {
        let d_m = horizontal_distance_m(pos, taf.lat, taf.lon);
        if d_m > STATION_RADIUS_M {
            continue;
        }
        let has_fresh_metar = metars.iter().any(|m| {
            m.icao_id.eq_ignore_ascii_case(&taf.icao_id)
                && (t_s - m.obs_time).abs() <= METAR_STALE_AFTER_S
        });
        if has_fresh_metar {
            continue;
        }
        let Some(fcst) = active_taf_period(taf, t_s) else {
            continue;
        };
        if best.is_none_or(|b| d_m < b.0) {
            best = Some((d_m, taf, fcst));
        }
    }
    let (d_m, taf, fcst) = best?;
    let w_h = libm::exp(-(d_m / 45_000.0).powi(2));
    let agl = (pos.height_m - taf.elev).max(0.0);
    let w_v = libm::exp(-(agl / 1_400.0).powi(2));
    let weight = (w_h * w_v).clamp(0.0, 0.85);
    let wind_ned_m_s = fcst
        .wspd
        .map(|spd| wind_ned_from_dir_kt(f64::from(fcst.wdir.unwrap_or(0)), f64::from(spd)));
    let gust_m_s = match (fcst.wgst, fcst.wspd) {
        (Some(g), Some(s)) => f64::from(g.saturating_sub(s)) * 0.514_444_444 * weight,
        _ => 0.0,
    };
    let precip = fcst.wx_string.as_deref().and_then(|wx| {
        let (kind, rate, _) = decode_wx_string(wx);
        (kind != PrecipitationKind::None).then_some((kind, rate * weight))
    });
    Some(MetarAssimilation {
        weight,
        temperature_k: None,
        dewpoint_k: None,
        altim_pa: None,
        wind_ned_m_s,
        gust_m_s,
        visibility_m: parse_visib_m(fcst.visib.as_deref()),
        precip,
    })
}

/// Extracts cloud decks from active TAF forecast periods when fresh METAR clouds are absent.
#[must_use]
pub fn taf_cloud_layers(
    tafs: &[AwcTaf],
    metars: &[AwcMetar],
    pos: &Geodetic,
    utc: UtcTime,
) -> Vec<CloudLayerSample> {
    let t_s = utc.unix_seconds().round() as i64;
    let Some((_, taf, fcst)) = tafs
        .iter()
        .filter_map(|taf| {
            let d_m = horizontal_distance_m(pos, taf.lat, taf.lon);
            if d_m > STATION_RADIUS_M {
                return None;
            }
            let has_fresh_metar = metars.iter().any(|m| {
                m.icao_id.eq_ignore_ascii_case(&taf.icao_id)
                    && (t_s - m.obs_time).abs() <= METAR_STALE_AFTER_S
                    && !m.clouds.is_empty()
            });
            if has_fresh_metar {
                return None;
            }
            active_taf_period(taf, t_s).map(|fcst| (d_m, taf, fcst))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return Vec::new();
    };
    fcst.clouds
        .iter()
        .filter_map(|c| awc_cloud_to_layer(c, taf.elev))
        .collect()
}

fn active_taf_period(taf: &AwcTaf, t_s: i64) -> Option<&AwcTafForecast> {
    taf.fcsts
        .iter()
        .rev()
        .find(|f| t_s >= f.time_from && t_s <= f.time_to)
}

/// Result of sampling advected [`StormCellReport`] objects:
/// `(edr, lwc_kg_m3, lightning_rate_per_min, precip, radar_dbz)`.
#[must_use]
pub fn assimilate_storm_cells(
    cells: &[StormCellReport],
    pos: &Geodetic,
    utc: UtcTime,
    temp_k: f64,
) -> (f64, f64, f64, Option<(PrecipitationKind, f64)>, f64) {
    let mut max_edr = 0.0_f64;
    let mut max_lwc = 0.0_f64;
    let mut max_flash = 0.0_f64;
    let mut max_dbz = -30.0_f64;
    let mut best_precip: Option<(PrecipitationKind, f64)> = None;

    for cell in cells {
        let (c_lat, c_lon) = cell.advected_lat_lon(utc);
        let d_m = horizontal_distance_m(pos, c_lat, c_lon);
        let radius = cell.core_radius_m.max(1_500.0);
        if d_m > radius * 2.5 || pos.height_m > cell.top_m + 1_500.0 {
            continue;
        }
        let h_atten = libm::exp(-(d_m / radius).powi(2));
        let v_atten = if pos.height_m > cell.top_m {
            (1.0 - (pos.height_m - cell.top_m) / 1_500.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let w = h_atten * v_atten;
        let dbz = -30.0 + (cell.max_dbz + 30.0) * w;
        max_dbz = max_dbz.max(dbz);
        let severe_boost = if cell.mesocyclone { 1.35 } else { 1.0 };
        max_edr = max_edr.max((0.25 + 0.008 * cell.max_dbz.max(0.0)) * severe_boost * w);
        max_lwc = max_lwc.max((cell.vil_kg_m2 / cell.top_m.max(4_000.0)).min(0.0025) * w);
        if cell.max_dbz >= 40.0 {
            max_flash = max_flash.max((cell.max_dbz - 35.0) * 0.8 * w);
        }
        let kind = if cell.hail_probability * h_atten > 0.45 && dbz >= 48.0 {
            PrecipitationKind::Hail
        } else if temp_k < 271.15 {
            PrecipitationKind::Snow
        } else if temp_k < 273.15 {
            PrecipitationKind::FreezingRain
        } else {
            PrecipitationKind::Rain
        };
        let rate = precip_rate_from_dbz(dbz, kind == PrecipitationKind::Snow);
        if best_precip.is_none_or(|(_, r)| rate > r) && rate > 0.1 {
            best_precip = Some((kind, rate));
        }
    }
    (max_edr, max_lwc, max_flash, best_precip, max_dbz)
}

/// Convective cloud towers & anvils generated from tracked [`StormCellReport`]s.
#[must_use]
pub fn storm_cell_cloud_layers(
    cells: &[StormCellReport],
    pos: &Geodetic,
    utc: UtcTime,
) -> Vec<CloudLayerSample> {
    let mut out = Vec::new();
    for cell in cells {
        let (c_lat, c_lon) = cell.advected_lat_lon(utc);
        let d_m = horizontal_distance_m(pos, c_lat, c_lon);
        let anvil_r = cell.core_radius_m.max(2_000.0) * 3.0;
        if d_m > anvil_r {
            continue;
        }
        let coverage = (libm::exp(-(d_m / anvil_r).powi(2)) * 0.95).clamp(0.15, 0.98) as f32;
        let core_w =
            (libm::exp(-(d_m / cell.core_radius_m.max(2_000.0)).powi(2))).clamp(0.0, 1.0) as f32;
        out.push(CloudLayerSample {
            layer: CloudSample {
                coverage,
                base_m: 900.0,
                top_m: (cell.top_m as f32).clamp(4_500.0, 16_000.0),
                kind: CloudKind::Convective,
            },
            density_kg_m3: 0.0011 * coverage,
            ice_fraction: 0.45,
            precipitation_shaft: core_w * ((cell.max_dbz as f32 - 25.0) / 35.0).clamp(0.0, 1.0),
            darkness: 0.45 * coverage,
        });
    }
    out
}
