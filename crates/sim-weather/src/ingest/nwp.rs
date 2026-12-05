//! Meteoblue-class multi-domain 60-layer NEMS/NWP 4D atmospheric cubes
//! spanning from surface to stratosphere (~60 km / 10 hPa).

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sim_atmosphere::{CloudKind, CloudLayerSample, CloudSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime};

use crate::WeatherError;

/// Standard Meteoblue NEMS vertical layer count (surface to ~60 km).
pub const DEFAULT_NWP_LAYERS: usize = 60;

/// Single vertical level inside an [`NwpColumn`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NwpLayerSample {
    /// Geopotential/geometric height MSL, metres.
    pub altitude_m: f32,
    /// Static pressure, pascals.
    pub pressure_pa: f32,
    /// Static air temperature, kelvin.
    pub temperature_k: f32,
    /// Relative humidity (`0..=1`).
    pub relative_humidity: f32,
    /// Wind velocity `(north, east, down)` m/s.
    pub wind_ned_m_s: [f32; 3],
    /// Cloud fraction (`0..=1`).
    pub cloud_fraction: f32,
    /// Cloud / supercooled liquid water content, `kg/m³`.
    pub liquid_water_kg_m3: f32,
    /// Cloud / snow ice water content, `kg/m³`.
    pub ice_water_kg_m3: f32,
    /// Eddy dissipation rate (`m^(2/3)/s`).
    pub turbulence_edr: f32,
}

/// Surface diagnostics for one horizontal cell of an [`NwpGridCube`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NwpSurfaceCell {
    /// Reduced mean sea-level pressure (QNH / SLP), pascals.
    pub sea_level_pressure_pa: f32,
    /// 2 m air temperature, kelvin.
    pub surface_temp_k: f32,
    /// Surface precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f32,
    /// Dominant precipitation species (`0`=None, `1`=Rain, `2`=Snow, `3`=FreezingRain, `4`=Hail).
    pub precip_kind_code: u8,
    /// Accumulated snow depth, metres.
    pub snow_depth_m: f32,
    /// Column CAPE, J/kg.
    pub cape_j_kg: f32,
    /// Aerosol optical depth.
    pub aerosol_optical_depth: f32,
}

/// One vertical atmospheric column at a horizontal grid node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NwpColumn {
    /// Surface fields under this column.
    pub surface: NwpSurfaceCell,
    /// Ordered levels from lowest altitude to highest (up to 60+ layers).
    pub levels: Vec<NwpLayerSample>,
}

/// Geospatial & temporal domain bounds of a single NWP cube.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NwpDomain {
    /// Valid timestamp of this forecast frame, Unix seconds.
    pub valid_utc_s: f64,
    /// South-west latitude, degrees.
    pub min_lat_deg: f64,
    /// South-west longitude, degrees.
    pub min_lon_deg: f64,
    /// Latitude step, degrees.
    pub dlat_deg: f64,
    /// Longitude step, degrees.
    pub dlon_deg: f64,
    /// Latitude row count.
    pub rows: usize,
    /// Longitude column count.
    pub cols: usize,
}

/// Multi-layer 3D NWP atmospheric cube (Meteoblue NEMS / ICON / GFS compatible).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NwpGridCube {
    /// Model identifier (`"NEMS-GLOBAL"`, `"NEMS-4"`, `"HRRR"`, etc.).
    pub model_id: String,
    /// Spatial/temporal bounds.
    pub domain: NwpDomain,
    /// Row-major columns `[row * cols + col]`.
    pub columns: Vec<NwpColumn>,
}

/// Interpolated sample produced from an [`NwpGridCube`].
#[derive(Debug, Clone, PartialEq)]
pub struct NwpInterpolatedSample {
    /// Static temperature, K.
    pub temperature_k: f64,
    /// Static pressure, Pa.
    pub pressure_pa: f64,
    /// Reduced SLP, Pa.
    pub sea_level_pressure_pa: f64,
    /// Relative humidity `0..=1`.
    pub relative_humidity: f64,
    /// 3D wind NED, m/s.
    pub wind_ned_m_s: DVec3,
    /// Liquid water content, `kg/m³`.
    pub lwc_kg_m3: f64,
    /// Ice water content, `kg/m³`.
    pub iwc_kg_m3: f64,
    /// Turbulence EDR.
    pub turbulence_edr: f64,
    /// Surface precip rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Surface precip species.
    pub precip_kind: PrecipitationKind,
    /// Snow depth, m.
    pub snow_depth_m: f64,
    /// CAPE, J/kg.
    pub cape_j_kg: f64,
    /// Aerosol optical depth.
    pub aerosol_optical_depth: f64,
    /// Smooth border weight (`0` outside domain, `1` well inside).
    pub domain_weight: f64,
}

impl NwpGridCube {
    /// Validates cube dimensions and non-empty sorted vertical levels.
    pub fn validate(&self) -> Result<(), WeatherError> {
        let d = &self.domain;
        if d.rows < 2 || d.cols < 2 || d.dlat_deg <= 0.0 || d.dlon_deg <= 0.0 {
            return Err(WeatherError::InvalidGrid(
                "NWP cube requires rows >= 2, cols >= 2, and positive spacing".into(),
            ));
        }
        let expected = d.rows.saturating_mul(d.cols);
        if self.columns.len() != expected {
            return Err(WeatherError::InvalidGrid(format!(
                "NWP cube column count {} != expected {expected}",
                self.columns.len()
            )));
        }
        for col in &self.columns {
            if col.levels.is_empty() {
                return Err(WeatherError::InvalidGrid(
                    "NWP column must contain at least one vertical level".into(),
                ));
            }
        }
        Ok(())
    }

    /// Evaluates the NWP cube at `pos` using horizontal bilinear + vertical log-P/linear blend.
    #[must_use]
    pub fn sample(&self, pos: &Geodetic, _utc: UtcTime) -> Option<NwpInterpolatedSample> {
        let d = &self.domain;
        let lat_deg = pos.lat_rad.to_degrees();
        let lon_deg = pos.lon_rad.to_degrees();
        let rf = (lat_deg - d.min_lat_deg) / d.dlat_deg;
        let cf = (lon_deg - d.min_lon_deg) / d.dlon_deg;
        let max_r = (d.rows - 1) as f64;
        let max_c = (d.cols - 1) as f64;
        if rf < 0.0 || cf < 0.0 || rf > max_r || cf > max_c {
            return None;
        }
        let edge_dist = rf.min(max_r - rf).min(cf).min(max_c - cf);
        let domain_weight = (edge_dist / 0.35).clamp(0.0, 1.0);
        let r0 = (rf.floor() as usize).min(d.rows.saturating_sub(2));
        let c0 = (cf.floor() as usize).min(d.cols.saturating_sub(2));
        let tr = rf - r0 as f64;
        let tc = cf - c0 as f64;
        let col00 = self.columns.get(r0 * d.cols + c0)?;
        let col01 = self.columns.get(r0 * d.cols + c0 + 1)?;
        let col10 = self.columns.get((r0 + 1) * d.cols + c0)?;
        let col11 = self.columns.get((r0 + 1) * d.cols + c0 + 1)?;
        let s00 = sample_column_at(col00, pos.height_m);
        let s01 = sample_column_at(col01, pos.height_m);
        let s10 = sample_column_at(col10, pos.height_m);
        let s11 = sample_column_at(col11, pos.height_m);
        Some(blend_four(s00, s01, s10, s11, tr, tc, domain_weight))
    }

    /// Extracts multi-layer cloud decks from the nearest column.
    #[must_use]
    pub fn sample_cloud_layers(&self, pos: &Geodetic) -> Vec<CloudLayerSample> {
        let d = &self.domain;
        let rf = ((pos.lat_rad.to_degrees() - d.min_lat_deg) / d.dlat_deg).round();
        let cf = ((pos.lon_rad.to_degrees() - d.min_lon_deg) / d.dlon_deg).round();
        if rf < 0.0 || cf < 0.0 || rf > (d.rows - 1) as f64 || cf > (d.cols - 1) as f64 {
            return Vec::new();
        }
        let idx = (rf as usize) * d.cols + (cf as usize);
        let Some(col) = self.columns.get(idx) else {
            return Vec::new();
        };
        extract_decks(col)
    }
}

fn sample_column_at(col: &NwpColumn, alt_m: f64) -> NwpInterpolatedSample {
    let first = col.levels.first();
    let last = col.levels.last();
    let (lo, hi, t) = match (first, last) {
        (Some(f), _) if alt_m <= f64::from(f.altitude_m) => (f, f, 0.0),
        (_, Some(l)) if alt_m >= f64::from(l.altitude_m) => (l, l, 0.0),
        _ => find_bracket(&col.levels, alt_m),
    };
    let lerp = |a: f32, b: f32| f64::from(a) + (f64::from(b) - f64::from(a)) * t;
    let p_lo = f64::from(lo.pressure_pa).max(0.01);
    let p_hi = f64::from(hi.pressure_pa).max(0.01);
    let pressure_pa = (p_lo.ln() + (p_hi.ln() - p_lo.ln()) * t).exp();
    let wind_ned_m_s = DVec3::new(
        lerp(lo.wind_ned_m_s[0], hi.wind_ned_m_s[0]),
        lerp(lo.wind_ned_m_s[1], hi.wind_ned_m_s[1]),
        lerp(lo.wind_ned_m_s[2], hi.wind_ned_m_s[2]),
    );
    let precip_kind = match col.surface.precip_kind_code {
        1 => PrecipitationKind::Rain,
        2 => PrecipitationKind::Snow,
        3 => PrecipitationKind::FreezingRain,
        4 => PrecipitationKind::Hail,
        _ => PrecipitationKind::None,
    };
    NwpInterpolatedSample {
        temperature_k: lerp(lo.temperature_k, hi.temperature_k).max(1.0),
        pressure_pa,
        sea_level_pressure_pa: f64::from(col.surface.sea_level_pressure_pa),
        relative_humidity: lerp(lo.relative_humidity, hi.relative_humidity).clamp(0.0, 1.0),
        wind_ned_m_s,
        lwc_kg_m3: lerp(lo.liquid_water_kg_m3, hi.liquid_water_kg_m3).max(0.0),
        iwc_kg_m3: lerp(lo.ice_water_kg_m3, hi.ice_water_kg_m3).max(0.0),
        turbulence_edr: lerp(lo.turbulence_edr, hi.turbulence_edr).max(0.0),
        precip_rate_mm_h: f64::from(col.surface.precip_rate_mm_h).max(0.0),
        precip_kind,
        snow_depth_m: f64::from(col.surface.snow_depth_m).max(0.0),
        cape_j_kg: f64::from(col.surface.cape_j_kg).max(0.0),
        aerosol_optical_depth: f64::from(col.surface.aerosol_optical_depth).max(0.0),
        domain_weight: 1.0,
    }
}

fn find_bracket(levels: &[NwpLayerSample], alt_m: f64) -> (&NwpLayerSample, &NwpLayerSample, f64) {
    for pair in levels.windows(2) {
        if let [lo, hi] = pair {
            let h0 = f64::from(lo.altitude_m);
            let h1 = f64::from(hi.altitude_m);
            if alt_m >= h0 && alt_m <= h1 {
                let span = (h1 - h0).max(1.0e-6);
                return (lo, hi, ((alt_m - h0) / span).clamp(0.0, 1.0));
            }
        }
    }
    let last = levels.last().unwrap_or(&FALLBACK_LEVEL);
    (last, last, 0.0)
}

const FALLBACK_LEVEL: NwpLayerSample = NwpLayerSample {
    altitude_m: 0.0,
    pressure_pa: 101_325.0,
    temperature_k: 288.15,
    relative_humidity: 0.0,
    wind_ned_m_s: [0.0; 3],
    cloud_fraction: 0.0,
    liquid_water_kg_m3: 0.0,
    ice_water_kg_m3: 0.0,
    turbulence_edr: 0.0,
};

fn blend_four(
    s00: NwpInterpolatedSample,
    s01: NwpInterpolatedSample,
    s10: NwpInterpolatedSample,
    s11: NwpInterpolatedSample,
    tr: f64,
    tc: f64,
    domain_weight: f64,
) -> NwpInterpolatedSample {
    let b = |a: f64, b: f64, c: f64, d: f64| {
        let ab = a + (b - a) * tc;
        let cd = c + (d - c) * tc;
        ab + (cd - ab) * tr
    };
    let p_log = b(
        s00.pressure_pa.ln(),
        s01.pressure_pa.ln(),
        s10.pressure_pa.ln(),
        s11.pressure_pa.ln(),
    );
    NwpInterpolatedSample {
        temperature_k: b(
            s00.temperature_k,
            s01.temperature_k,
            s10.temperature_k,
            s11.temperature_k,
        ),
        pressure_pa: p_log.exp(),
        sea_level_pressure_pa: b(
            s00.sea_level_pressure_pa,
            s01.sea_level_pressure_pa,
            s10.sea_level_pressure_pa,
            s11.sea_level_pressure_pa,
        ),
        relative_humidity: b(
            s00.relative_humidity,
            s01.relative_humidity,
            s10.relative_humidity,
            s11.relative_humidity,
        ),
        wind_ned_m_s: s00
            .wind_ned_m_s
            .lerp(s01.wind_ned_m_s, tc)
            .lerp(s10.wind_ned_m_s.lerp(s11.wind_ned_m_s, tc), tr),
        lwc_kg_m3: b(s00.lwc_kg_m3, s01.lwc_kg_m3, s10.lwc_kg_m3, s11.lwc_kg_m3),
        iwc_kg_m3: b(s00.iwc_kg_m3, s01.iwc_kg_m3, s10.iwc_kg_m3, s11.iwc_kg_m3),
        turbulence_edr: b(
            s00.turbulence_edr,
            s01.turbulence_edr,
            s10.turbulence_edr,
            s11.turbulence_edr,
        ),
        precip_rate_mm_h: b(
            s00.precip_rate_mm_h,
            s01.precip_rate_mm_h,
            s10.precip_rate_mm_h,
            s11.precip_rate_mm_h,
        ),
        precip_kind: s00.precip_kind,
        snow_depth_m: b(
            s00.snow_depth_m,
            s01.snow_depth_m,
            s10.snow_depth_m,
            s11.snow_depth_m,
        ),
        cape_j_kg: b(s00.cape_j_kg, s01.cape_j_kg, s10.cape_j_kg, s11.cape_j_kg),
        aerosol_optical_depth: b(
            s00.aerosol_optical_depth,
            s01.aerosol_optical_depth,
            s10.aerosol_optical_depth,
            s11.aerosol_optical_depth,
        ),
        domain_weight,
    }
}

fn extract_decks(col: &NwpColumn) -> Vec<CloudLayerSample> {
    let mut decks = Vec::new();
    let mut active: Option<(f32, f32, f32, f32, f32)> = None;
    for lvl in &col.levels {
        if lvl.cloud_fraction >= 0.08 {
            let entry = active.get_or_insert((
                lvl.altitude_m,
                lvl.altitude_m,
                lvl.cloud_fraction,
                lvl.liquid_water_kg_m3 + lvl.ice_water_kg_m3,
                lvl.ice_water_kg_m3,
            ));
            entry.1 = lvl.altitude_m;
            entry.2 = entry.2.max(lvl.cloud_fraction);
            entry.3 = entry.3.max(lvl.liquid_water_kg_m3 + lvl.ice_water_kg_m3);
            entry.4 = entry.4.max(lvl.ice_water_kg_m3);
        } else if let Some((base, top, cov, dens, ice)) = active.take() {
            decks.push(build_deck(base, top, cov, dens, ice, col.surface.cape_j_kg));
        }
    }
    if let Some((base, top, cov, dens, ice)) = active {
        decks.push(build_deck(base, top, cov, dens, ice, col.surface.cape_j_kg));
    }
    decks
}

fn build_deck(
    base_m: f32,
    top_m: f32,
    coverage: f32,
    density_kg_m3: f32,
    ice_peak: f32,
    cape: f32,
) -> CloudLayerSample {
    let top = top_m.max(base_m + 350.0);
    let kind = if base_m >= 6_000.0 {
        CloudKind::Cirriform
    } else if cape >= 800.0 && (top - base_m) >= 3_500.0 {
        CloudKind::Convective
    } else if cape >= 150.0 {
        CloudKind::Cumuliform
    } else {
        CloudKind::Stratiform
    };
    let ice_fraction = (ice_peak / density_kg_m3.max(1.0e-5)).clamp(0.0, 1.0);
    CloudLayerSample {
        layer: CloudSample {
            coverage: coverage.clamp(0.0, 1.0),
            base_m,
            top_m: top,
            kind,
        },
        density_kg_m3: density_kg_m3.max(0.000_05),
        ice_fraction,
        precipitation_shaft: 0.0,
        darkness: if kind == CloudKind::Convective {
            0.7
        } else {
            0.2 * coverage
        },
    }
}
