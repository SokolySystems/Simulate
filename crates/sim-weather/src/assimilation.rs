//! Multi-source 4D meteorological data assimilation: NWP cubes, AWC METARs/TAFs,
//! Winds Aloft, PIREPs, SIGMETs/G-AIRMETs, NEXRAD mosaics, and FAA NOTAM FICONs.

use glam::DVec3;
use sim_atmosphere::{
    CloudKind, CloudLayerSample, CloudSample, PrecipitationKind, RunwaySurfaceCondition,
};
use sim_geo::{Geodetic, UtcTime};

use crate::ingest::WeatherFeedBundle;
use crate::ingest::awc::{
    AwcCloudLayer, AwcHazardType, AwcMetar, AwcWindTemp, AwcWindTempLevel, decode_wx_string,
    parse_visib_m,
};
use crate::ingest::notam::{NotamRecord, parse_runway_condition_from_notam};
use crate::thermo::{dewpoint_from_t_rh, relative_humidity_from_t_td};

mod forecast;

pub use forecast::{
    assimilate_storm_cells, assimilate_tafs, storm_cell_cloud_layers, taf_cloud_layers,
};

const KNOTS_TO_M_S: f64 = 0.514_444_444;
const FEET_TO_M: f64 = 0.3048;

/// Local surface assimilation state blended from nearby [`AwcMetar`] stations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetarAssimilation {
    /// Blend weight (`0..=1`) based on station proximity & height above ground.
    pub weight: f64,
    /// Blended temperature, K.
    pub temperature_k: Option<f64>,
    /// Blended dewpoint, K.
    pub dewpoint_k: Option<f64>,
    /// Blended QNH / altimeter setting, Pa.
    pub altim_pa: Option<f64>,
    /// Blended horizontal wind NED, m/s.
    pub wind_ned_m_s: Option<DVec3>,
    /// Blended wind gust speed, m/s.
    pub gust_m_s: f64,
    /// Blended visibility, m.
    pub visibility_m: Option<f64>,
    /// Active precipitation kind and rate, `mm/h`.
    pub precip: Option<(PrecipitationKind, f64)>,
}

/// Computes horizontal great-circle-approx distance in metres between `pos` and `(lat_deg, lon_deg)`.
#[must_use]
pub fn horizontal_distance_m(pos: &Geodetic, lat_deg: f64, lon_deg: f64) -> f64 {
    let lat0 = pos.lat_rad.to_degrees();
    let lon0 = pos.lon_rad.to_degrees();
    let cos_lat = libm::cos(0.5 * (pos.lat_rad + lat_deg.to_radians()))
        .abs()
        .max(0.1);
    let dn = (lat0 - lat_deg) * 111_320.0;
    let de = (lon0 - lon_deg) * 111_320.0 * cos_lat;
    libm::hypot(dn, de)
}

/// Point-in-polygon test on `(lat_deg, lon_deg)` vertices.
#[must_use]
pub fn point_in_polygon(lat_deg: f64, lon_deg: f64, polygon: &[(f64, f64)]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut prev = polygon.last().copied().unwrap_or((0.0, 0.0));
    for &(cur_lat, cur_lon) in polygon {
        let cond = (cur_lat > lat_deg) != (prev.0 > lat_deg);
        if cond {
            let x_intersect =
                (prev.1 - cur_lon) * (lat_deg - cur_lat) / (prev.0 - cur_lat + 1.0e-12) + cur_lon;
            if lon_deg < x_intersect {
                inside = !inside;
            }
        }
        prev = (cur_lat, cur_lon);
    }
    inside
}

/// Converts meteorological wind `(dir_from_deg, speed_kt)` into NED velocity (where air moves toward).
#[must_use]
pub fn wind_ned_from_dir_kt(dir_from_deg: f64, speed_kt: f64) -> DVec3 {
    let speed_m_s = speed_kt * KNOTS_TO_M_S;
    let to_rad = (dir_from_deg + 180.0).to_radians();
    let (s, c) = libm::sincos(to_rad);
    DVec3::new(speed_m_s * c, speed_m_s * s, 0.0)
}

/// Assimilates nearby [`AwcMetar`] stations at `pos` with Gaussian horizontal & PBL vertical decay.
#[must_use]
pub fn assimilate_metars(metars: &[AwcMetar], pos: &Geodetic) -> Option<MetarAssimilation> {
    const RADIUS_M: f64 = 90_000.0;
    let mut w_sum = 0.0;
    let mut t_sum = 0.0;
    let mut t_w = 0.0;
    let mut td_sum = 0.0;
    let mut td_w = 0.0;
    let mut qnh_sum = 0.0;
    let mut qnh_w = 0.0;
    let mut wind_sum = DVec3::ZERO;
    let mut wind_w = 0.0;
    let mut gust_max = 0.0_f64;
    let mut vis_min: Option<f64> = None;
    let mut precip_best: Option<(PrecipitationKind, f64, f64)> = None;

    for m in metars {
        let d_m = horizontal_distance_m(pos, m.lat, m.lon);
        if d_m > RADIUS_M * 1.8 {
            continue;
        }
        let w_h = libm::exp(-(d_m / 45_000.0).powi(2));
        let agl = (pos.height_m - m.elev).max(0.0);
        let w_v = libm::exp(-(agl / 1_400.0).powi(2));
        let w = w_h * w_v;
        if w < 1.0e-4 {
            continue;
        }
        w_sum += w;
        if let Some(tc) = m.temp {
            t_sum += (tc + 273.15 - 0.0065 * agl) * w;
            t_w += w;
        }
        if let Some(dc) = m.dewp {
            td_sum += (dc + 273.15 - 0.0018 * agl) * w;
            td_w += w;
        }
        if let Some(altim) = m.altim.or(m.slp) {
            qnh_sum += altim * 100.0 * w_h;
            qnh_w += w_h;
        }
        if let Some(spd) = m.wspd {
            let dir = f64::from(m.wdir.unwrap_or(0));
            wind_sum += wind_ned_from_dir_kt(dir, f64::from(spd)) * w;
            wind_w += w;
            if let Some(gst) = m.wgst {
                gust_max = gust_max.max(f64::from(gst.saturating_sub(spd)) * KNOTS_TO_M_S * w);
            }
        }
        if let Some(vm) = parse_visib_m(m.visib.as_deref()) {
            vis_min = Some(vis_min.map_or(vm, |cur| cur.min(vm)));
        }
        if let Some(wx) = m.wx_string.as_deref() {
            let (kind, rate, _) = decode_wx_string(wx);
            if kind != PrecipitationKind::None && precip_best.is_none_or(|p| w > p.2) {
                precip_best = Some((kind, rate * w, w));
            }
        }
    }
    if w_sum <= 1.0e-5 {
        return None;
    }
    Some(MetarAssimilation {
        weight: w_sum.clamp(0.0, 1.0),
        temperature_k: (t_w > 0.0).then_some(t_sum / t_w),
        dewpoint_k: (td_w > 0.0).then_some(td_sum / td_w),
        altim_pa: (qnh_w > 0.0).then_some(qnh_sum / qnh_w),
        wind_ned_m_s: (wind_w > 0.0).then_some(wind_sum / wind_w),
        gust_m_s: gust_max,
        visibility_m: vis_min,
        precip: precip_best.map(|(k, r, _)| (k, r)),
    })
}

/// Extracts cloud layers from the closest METAR within 90 km.
#[must_use]
pub fn metar_cloud_layers(metars: &[AwcMetar], pos: &Geodetic) -> Vec<CloudLayerSample> {
    let Some((nearest, _)) = metars
        .iter()
        .map(|m| (m, horizontal_distance_m(pos, m.lat, m.lon)))
        .filter(|(_, d)| *d <= 90_000.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return Vec::new();
    };
    nearest
        .clouds
        .iter()
        .filter_map(|c| awc_cloud_to_layer(c, nearest.elev))
        .collect()
}

fn awc_cloud_to_layer(c: &AwcCloudLayer, elev_m: f64) -> Option<CloudLayerSample> {
    let coverage = match c.cover.as_str() {
        "FEW" => 0.25_f32,
        "SCT" => 0.50,
        "BKN" => 0.80,
        "OVC" | "VV" => 1.00,
        _ => return None,
    };
    let base_m = (elev_m + f64::from(c.base?) * FEET_TO_M) as f32;
    let is_cb = matches!(c.cloud_type.as_deref(), Some("CB"));
    let is_tcu = matches!(c.cloud_type.as_deref(), Some("TCU"));
    let kind = if is_cb {
        CloudKind::Convective
    } else if is_tcu {
        CloudKind::Cumuliform
    } else if base_m >= 6_000.0 {
        CloudKind::Cirriform
    } else {
        CloudKind::Stratiform
    };
    let thickness = match kind {
        CloudKind::Convective => 8_500.0,
        CloudKind::Cumuliform => 2_400.0,
        CloudKind::Cirriform => 1_200.0,
        CloudKind::Stratiform => 1_100.0,
    };
    Some(CloudLayerSample::from_sample(CloudSample {
        coverage,
        base_m,
        top_m: base_m + thickness,
        kind,
    }))
}

/// Interpolates upper-level winds and temperatures from [`AwcWindTemp`] stations.
#[must_use]
pub fn assimilate_winds_aloft(
    tables: &[AwcWindTemp],
    pos: &Geodetic,
    utc: UtcTime,
) -> Option<(DVec3, Option<f64>, f64)> {
    let t_s = utc.unix_seconds().round() as i64;
    let mut w_sum = 0.0;
    let mut wind_sum = DVec3::ZERO;
    let mut temp_sum = 0.0;
    let mut temp_w = 0.0;
    for tbl in tables {
        if t_s < tbl.valid_from - 7_200 || t_s > tbl.valid_to + 7_200 || tbl.levels.is_empty() {
            continue;
        }
        let d_m = horizontal_distance_m(pos, tbl.lat, tbl.lon);
        let w = libm::exp(-(d_m / 250_000.0).powi(2));
        if w < 1.0e-3 {
            continue;
        }
        let (wind_lvl, temp_lvl) = interpolate_fd_levels(&tbl.levels, pos.height_m);
        wind_sum += wind_lvl * w;
        w_sum += w;
        if let Some(t) = temp_lvl {
            temp_sum += t * w;
            temp_w += w;
        }
    }
    if w_sum <= 1.0e-5 {
        return None;
    }
    let alt_fade = ((pos.height_m - 300.0) / 600.0).clamp(0.0, 1.0);
    Some((
        wind_sum / w_sum,
        (temp_w > 0.0).then_some(temp_sum / temp_w),
        0.85 * alt_fade * w_sum.clamp(0.0, 1.0),
    ))
}

fn interpolate_fd_levels(levels: &[AwcWindTempLevel], alt_m: f64) -> (DVec3, Option<f64>) {
    let alt_ft = alt_m / FEET_TO_M;
    let level_vec = |l: &AwcWindTempLevel| -> DVec3 {
        l.wind_dir_deg.map_or(DVec3::ZERO, |dir| {
            wind_ned_from_dir_kt(f64::from(dir), f64::from(l.wind_speed_kt))
        })
    };
    let Some(first) = levels.first() else {
        return (DVec3::ZERO, None);
    };
    if alt_ft <= f64::from(first.altitude_ft) {
        return (level_vec(first), first.temp_c.map(|c| c + 273.15));
    }
    for pair in levels.windows(2) {
        if let [lo, hi] = pair {
            let h0 = f64::from(lo.altitude_ft);
            let h1 = f64::from(hi.altitude_ft);
            if alt_ft >= h0 && alt_ft <= h1 {
                let t = ((alt_ft - h0) / (h1 - h0).max(1.0)).clamp(0.0, 1.0);
                let w = level_vec(lo).lerp(level_vec(hi), t);
                let temp = match (lo.temp_c, hi.temp_c) {
                    (Some(a), Some(b)) => Some((a + (b - a) * t) + 273.15),
                    (Some(a), None) => Some(a + 273.15),
                    (None, Some(b)) => Some(b + 273.15),
                    (None, None) => None,
                };
                return (w, temp);
            }
        }
    }
    let last = levels.last().unwrap_or(first);
    (level_vec(last), last.temp_c.map(|c| c + 273.15))
}

/// Evaluates extra turbulence EDR and icing LWC from PIREPs, SIGMETs, and G-AIRMETs.
#[must_use]
pub fn assimilate_hazards(
    bundle: &WeatherFeedBundle,
    pos: &Geodetic,
    utc: UtcTime,
) -> (f64, f64, f64) {
    let t_s = utc.unix_seconds().round() as i64;
    let lat_deg = pos.lat_rad.to_degrees();
    let lon_deg = pos.lon_rad.to_degrees();
    let alt_ft = pos.height_m / FEET_TO_M;
    let mut edr = 0.0_f64;
    let mut lwc = 0.0_f64;
    let mut conv = 0.0_f64;

    for p in &bundle.pireps {
        let d_m = horizontal_distance_m(pos, p.lat, p.lon);
        let dz_ft = (alt_ft - f64::from(p.flight_level) * 100.0).abs();
        if d_m < 80_000.0 && dz_ft < 3_000.0 {
            let w = libm::exp(-(d_m / 40_000.0).powi(2)) * (1.0 - dz_ft / 3_000.0);
            edr = edr.max(f64::from(p.turb_intensity) * 0.14 * w);
            lwc = lwc.max(f64::from(p.icing_intensity) * 0.000_22 * w);
        }
    }
    for s in &bundle.sigmets {
        if t_s >= s.valid_from
            && t_s <= s.valid_to
            && alt_ft >= f64::from(s.base_ft)
            && alt_ft <= f64::from(s.top_ft)
            && point_in_polygon(lat_deg, lon_deg, &s.polygon)
        {
            match s.hazard {
                AwcHazardType::Turbulence => edr = edr.max(0.45),
                AwcHazardType::Icing => lwc = lwc.max(0.000_65),
                AwcHazardType::Convection => conv = 1.0,
                _ => {}
            }
        }
    }
    for a in &bundle.airmets {
        if t_s >= a.valid_time
            && t_s <= a.valid_time.saturating_add(a.duration_s.max(10_800))
            && alt_ft >= f64::from(a.base_ft)
            && alt_ft <= f64::from(a.top_ft)
            && point_in_polygon(lat_deg, lon_deg, &a.polygon)
        {
            match a.hazard {
                AwcHazardType::Turbulence => edr = edr.max(0.26),
                AwcHazardType::Icing => lwc = lwc.max(0.000_35),
                AwcHazardType::Convection => conv = conv.max(0.5),
                _ => {}
            }
        }
    }
    (edr, lwc, conv)
}

/// Resolves runway contamination beneath `pos` from active FICON/SNOWTAM NOTAMs.
#[must_use]
pub fn runway_condition_from_notams(
    notams: &[NotamRecord],
    pos: &Geodetic,
    utc: UtcTime,
) -> Option<RunwaySurfaceCondition> {
    let t_s = utc.unix_seconds().round() as i64;
    let mut best: Option<(f64, RunwaySurfaceCondition)> = None;
    for n in notams {
        if t_s < n.start_time || n.end_time.is_some_and(|e| t_s > e) {
            continue;
        }
        let d_m = horizontal_distance_m(pos, n.lat, n.lon);
        if d_m > n.radius_m {
            continue;
        }
        if let Some(cond) = parse_runway_condition_from_notam(&n.text)
            && best.is_none_or(|b| d_m < b.0)
        {
            best = Some((d_m, cond));
        }
    }
    best.map(|(_, c)| c)
}

/// Computes RH from optional METAR temperature/dewpoint pair, preserving valid bounds.
#[must_use]
pub fn blended_humidity(temp_k: f64, dewpoint_k: Option<f64>, fallback_rh: f64) -> (f64, f64) {
    match dewpoint_k {
        Some(td) => {
            let rh = relative_humidity_from_t_td(temp_k, td);
            (rh, td.min(temp_k))
        }
        None => (fallback_rh, dewpoint_from_t_rh(temp_k, fallback_rh)),
    }
}
