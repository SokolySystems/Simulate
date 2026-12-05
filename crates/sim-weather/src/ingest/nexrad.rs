//! NEXRAD Level II/III & NOAA MRMS radar reflectivity mosaics and storm-cell
//! tracks with Lagrangian advection.

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sim_atmosphere::{CLEAR_RADAR_DBZ, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime};

use crate::WeatherError;

/// One 2D composite / CAPPI radar mosaic tile mirroring MRMS / NEXRAD products.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadarMosaicGrid {
    /// Grid reference timestamp, Unix seconds.
    pub valid_utc_s: f64,
    /// South-west corner latitude, degrees.
    pub origin_lat_deg: f64,
    /// South-west corner longitude, degrees.
    pub origin_lon_deg: f64,
    /// Latitude spacing per row, degrees (`> 0`).
    pub dlat_deg: f64,
    /// Longitude spacing per column, degrees (`> 0`).
    pub dlon_deg: f64,
    /// Number of latitude rows.
    pub rows: usize,
    /// Number of longitude columns.
    pub cols: usize,
    /// Mean advection velocity `(north, east, down)` m/s for Lagrangian nowcasting.
    pub storm_motion_ned_m_s: [f64; 3],
    /// Composite reflectivity (`dBZ`), row-major `[row * cols + col]`.
    pub reflectivity_dbz: Vec<f32>,
    /// Echo top altitude (`18 dBZ` top), metres MSL.
    pub echo_top_m: Vec<f32>,
    /// Vertically integrated liquid, `kg/m²`.
    pub vil_kg_m2: Vec<f32>,
}

/// Output of sampling a [`RadarMosaicGrid`] at a geodetic point and time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarSample {
    /// Reflectivity at the advected point, dBZ.
    pub reflectivity_dbz: f64,
    /// Echo top altitude, metres MSL.
    pub echo_top_m: f64,
    /// Vertically integrated liquid, `kg/m²`.
    pub vil_kg_m2: f64,
    /// Inferred hydrometeor type given ambient temperature.
    pub precip_kind: PrecipitationKind,
}

impl RadarMosaicGrid {
    /// Validates grid dimensions and coordinate steps.
    pub fn validate(&self) -> Result<(), WeatherError> {
        if self.rows < 2 || self.cols < 2 || self.dlat_deg <= 0.0 || self.dlon_deg <= 0.0 {
            return Err(WeatherError::InvalidGrid(
                "radar mosaic requires rows >= 2, cols >= 2, and positive spacing".into(),
            ));
        }
        let expected = self.rows.saturating_mul(self.cols);
        if self.reflectivity_dbz.len() != expected
            || self.echo_top_m.len() != expected
            || self.vil_kg_m2.len() != expected
        {
            return Err(WeatherError::InvalidGrid(format!(
                "radar mosaic length mismatch: expected {expected}"
            )));
        }
        Ok(())
    }

    /// Samples reflectivity, echo top, and VIL using Lagrangian advection back to `valid_utc_s`.
    #[must_use]
    pub fn sample_advected(
        &self,
        pos: &Geodetic,
        utc: UtcTime,
        temp_k: f64,
    ) -> Option<RadarSample> {
        let dt_s = (utc.unix_seconds() - self.valid_utc_s).clamp(-1_800.0, 3_600.0);
        let lat_deg = pos.lat_rad.to_degrees();
        let lon_deg = pos.lon_rad.to_degrees();
        let cos_lat = libm::cos(pos.lat_rad).abs().max(0.1);
        let src_lat = lat_deg - (self.storm_motion_ned_m_s[0] * dt_s) / 111_320.0;
        let src_lon = lon_deg - (self.storm_motion_ned_m_s[1] * dt_s) / (111_320.0 * cos_lat);
        let rf = (src_lat - self.origin_lat_deg) / self.dlat_deg;
        let cf = (src_lon - self.origin_lon_deg) / self.dlon_deg;
        if rf < 0.0 || cf < 0.0 || rf > (self.rows - 1) as f64 || cf > (self.cols - 1) as f64 {
            return None;
        }
        let r0 = (rf.floor() as usize).min(self.rows.saturating_sub(2));
        let c0 = (cf.floor() as usize).min(self.cols.saturating_sub(2));
        let tr = rf - r0 as f64;
        let tc = cf - c0 as f64;
        let dbz = bilerp(&self.reflectivity_dbz, self.cols, r0, c0, tr, tc);
        let top = bilerp(&self.echo_top_m, self.cols, r0, c0, tr, tc).max(0.0);
        let vil = bilerp(&self.vil_kg_m2, self.cols, r0, c0, tr, tc).max(0.0);
        if dbz <= CLEAR_RADAR_DBZ + 2.0 || pos.height_m > top + 1_500.0 {
            return None;
        }
        let vert_fade = if pos.height_m > top {
            (1.0 - (pos.height_m - top) / 1_500.0).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eff_dbz = CLEAR_RADAR_DBZ + (dbz - CLEAR_RADAR_DBZ) * vert_fade;
        let precip_kind = classify_radar_precip(eff_dbz, vil, temp_k);
        Some(RadarSample {
            reflectivity_dbz: eff_dbz,
            echo_top_m: top,
            vil_kg_m2: vil,
            precip_kind,
        })
    }
}

fn bilerp(data: &[f32], cols: usize, r0: usize, c0: usize, tr: f64, tc: f64) -> f64 {
    let i00 = r0.saturating_mul(cols).saturating_add(c0);
    let i01 = i00.saturating_add(1);
    let i10 = i00.saturating_add(cols);
    let i11 = i10.saturating_add(1);
    let v00 = f64::from(data.get(i00).copied().unwrap_or(0.0));
    let v01 = f64::from(data.get(i01).copied().unwrap_or(0.0));
    let v10 = f64::from(data.get(i10).copied().unwrap_or(0.0));
    let v11 = f64::from(data.get(i11).copied().unwrap_or(0.0));
    let a = v00 + (v01 - v00) * tc;
    let b = v10 + (v11 - v10) * tc;
    a + (b - a) * tr
}

fn classify_radar_precip(dbz: f64, vil_kg_m2: f64, temp_k: f64) -> PrecipitationKind {
    if dbz < 12.0 {
        return PrecipitationKind::None;
    }
    if dbz >= 52.0 || vil_kg_m2 >= 35.0 {
        return PrecipitationKind::Hail;
    }
    let t_c = temp_k - 273.15;
    if t_c < -2.0 {
        PrecipitationKind::Snow
    } else if t_c < 0.0 {
        PrecipitationKind::FreezingRain
    } else if dbz < 22.0 {
        PrecipitationKind::Drizzle
    } else {
        PrecipitationKind::Rain
    }
}

/// NEXRAD SCIT / Storm Cell Identification and Tracking report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StormCellReport {
    /// Cell ID (`A0`, `B3`, etc.).
    pub cell_id: String,
    /// Centroid latitude at `valid_utc_s`, degrees.
    pub lat: f64,
    /// Centroid longitude at `valid_utc_s`, degrees.
    pub lon: f64,
    /// Reference timestamp, Unix seconds.
    pub valid_utc_s: f64,
    /// Motion vector `(north, east, 0)` m/s.
    pub motion_ned_m_s: [f64; 3],
    /// Core radius, metres.
    pub core_radius_m: f64,
    /// Peak reflectivity, dBZ.
    pub max_dbz: f64,
    /// Cell VIL, `kg/m²`.
    pub vil_kg_m2: f64,
    /// Echo top altitude, metres MSL.
    pub top_m: f64,
    /// Severe hail probability (`0..=1`).
    pub hail_probability: f64,
    /// Whether radar detects mesocyclone / TVS rotation.
    pub mesocyclone: bool,
}

impl StormCellReport {
    /// Advected horizontal centroid `(lat_deg, lon_deg)` at `utc`.
    #[must_use]
    pub fn advected_lat_lon(&self, utc: UtcTime) -> (f64, f64) {
        let dt = (utc.unix_seconds() - self.valid_utc_s).clamp(-1_800.0, 3_600.0);
        let v = DVec3::from_array(self.motion_ned_m_s);
        let cos_lat = libm::cos(self.lat.to_radians()).abs().max(0.1);
        (
            self.lat + v.x * dt / 111_320.0,
            self.lon + v.y * dt / (111_320.0 * cos_lat),
        )
    }
}
