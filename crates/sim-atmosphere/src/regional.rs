//! Spatially varying mesoscale and NEXRAD radar weather grids.
//!
//! [`RegionalWeatherGrid`] ingests geographic reflectivity mosaics (`dBZ` from NEXRAD WSR-88D /
//! MRMS or future live feeds) or synthesizes mesoscale storm cells for local simulation presets.
//! Both the GPU cloud/rain-shaft texture and [`CloudField`] atmospheric sampling read the same
//! grid so flight dynamics, sensors, and visuals share one meteorological truth.

use crate::{CloudField, CloudKind, CloudSample, WeatherConditions, WeatherPreset};
use sim_geo::{Geodetic, UtcTime};

const EARTH_RADIUS_M: f64 = 6_371_000.0;
const GPU_WEATHER_SIZE: usize = 256;

/// Geographic bounding box (WGS84 degrees) of a [`RegionalWeatherGrid`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionalWeatherBounds {
    /// Southern latitude boundary (degrees).
    pub min_lat_deg: f64,
    /// Northern latitude boundary (degrees).
    pub max_lat_deg: f64,
    /// Western longitude boundary (degrees).
    pub min_lon_deg: f64,
    /// Eastern longitude boundary (degrees).
    pub max_lon_deg: f64,
}

impl RegionalWeatherBounds {
    /// Builds a symmetric square-kilometre bounding box centred at `(center_lat_deg, center_lon_deg)`.
    #[must_use]
    pub fn centered_km(center_lat_deg: f64, center_lon_deg: f64, half_extent_km: f64) -> Self {
        let half_m = half_extent_km.max(4.0) * 1_000.0;
        let d_lat = (half_m / EARTH_RADIUS_M).to_degrees();
        let cos_lat = center_lat_deg.to_radians().cos().abs().max(0.15);
        let d_lon = (half_m / (EARTH_RADIUS_M * cos_lat)).to_degrees();
        Self {
            min_lat_deg: (center_lat_deg - d_lat).clamp(-89.0, 89.0),
            max_lat_deg: (center_lat_deg + d_lat).clamp(-89.0, 89.0),
            min_lon_deg: center_lon_deg - d_lon,
            max_lon_deg: center_lon_deg + d_lon,
        }
    }

    /// Approximate `(east_span_m, north_span_m)` physical dimensions of the domain.
    #[must_use]
    pub fn extent_m(self) -> (f64, f64) {
        let mid_lat = 0.5 * (self.min_lat_deg + self.max_lat_deg);
        let cos_lat = mid_lat.to_radians().cos().abs().max(0.15);
        let d_lat = (self.max_lat_deg - self.min_lat_deg).abs().max(1e-5);
        let d_lon = (self.max_lon_deg - self.min_lon_deg).abs().max(1e-5);
        let north_m = d_lat.to_radians() * EARTH_RADIUS_M;
        let east_m = d_lon.to_radians() * EARTH_RADIUS_M * cos_lat;
        (east_m, north_m)
    }

    /// Tangent-plane `(east_m, north_m)` offset of `(lat_deg, lon_deg)` from the SW corner.
    #[must_use]
    pub fn offset_m_from_sw(self, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
        let mid_lat = 0.5 * (self.min_lat_deg + self.max_lat_deg);
        let cos_lat = mid_lat.to_radians().cos().abs().max(0.15);
        let north_m = (lat_deg - self.min_lat_deg).to_radians() * EARTH_RADIUS_M;
        let east_m = (lon_deg - self.min_lon_deg).to_radians() * EARTH_RADIUS_M * cos_lat;
        (east_m, north_m)
    }

    /// Normalized `(u_east, v_north)` coordinates in `0..=1` if inside the domain.
    #[must_use]
    pub fn uv_of(self, lat_deg: f64, lon_deg: f64) -> Option<(f32, f32)> {
        let d_lat = self.max_lat_deg - self.min_lat_deg;
        let d_lon = self.max_lon_deg - self.min_lon_deg;
        if d_lat <= 1e-6 || d_lon <= 1e-6 {
            return None;
        }
        let u = (lon_deg - self.min_lon_deg) / d_lon;
        let v = (lat_deg - self.min_lat_deg) / d_lat;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some((u as f32, v as f32))
    }
}

/// One spatial cell of regional weather derived from radar reflectivity or preset synthesis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionalWeatherCell {
    /// Cloud fraction `0.0..=1.0`.
    pub cloud_coverage: f32,
    /// Vertical cloud development / convective factor (`0.0` stratus, `1.0` deep convective).
    pub cloud_type: f32,
    /// Normalized local precipitation rate `0.0..=1.0`.
    pub precip_intensity: f32,
    /// Local meteorological horizontal visibility (metres).
    pub visibility_m: f32,
    /// Local cloud ceiling altitude MSL (metres).
    pub ceiling_m: f32,
    /// Base radar reflectivity factor (`dBZ`, `0.0..=75.0`).
    pub reflectivity_dbz: f32,
}

/// Converts NEXRAD radar reflectivity (`dBZ`) to rainfall rate (`mm/h`) via Marshall-Palmer
/// (`Z = 200 R^1.6`), clamping noise below `5 dBZ` to zero.
#[must_use]
pub fn reflectivity_dbz_to_precip_rate_mm_h(dbz: f32) -> f32 {
    if !dbz.is_finite() || dbz <= 5.0 {
        return 0.0;
    }
    let z = 10.0_f64.powf(f64::from(dbz.clamp(5.0, 75.0)) * 0.1);
    (z / 200.0).powf(1.0 / 1.6) as f32
}

/// Maps liquid precipitation rate (`mm/h`) to normalized intensity `[0.0..=1.0]`.
#[must_use]
pub fn precip_rate_to_intensity(rate_mm_h: f32) -> f32 {
    if !rate_mm_h.is_finite() || rate_mm_h <= 0.0 {
        return 0.0;
    }
    (1.0 - (-rate_mm_h / 18.0).exp()).clamp(0.0, 1.0)
}

/// Estimates horizontal rainfall visibility (`m`) from precipitation rate (`mm/h`) and clear
/// background visibility via empirical rainfall extinction + Koschmieder contrast threshold.
#[must_use]
pub fn precip_rate_to_visibility_m(rate_mm_h: f32, clear_visibility_m: f32) -> f32 {
    let base_vis = if clear_visibility_m.is_finite() {
        clear_visibility_m.clamp(500.0, 120_000.0)
    } else {
        36_000.0
    };
    let rate = if rate_mm_h.is_finite() {
        rate_mm_h.max(0.0)
    } else {
        0.0
    };
    let rain_ext = if rate > 0.01 {
        0.000_28 * rate.powf(0.68)
    } else {
        0.0
    };
    let base_ext = 3.912 / base_vis;
    (3.912 / (base_ext + rain_ext)).clamp(400.0, 120_000.0)
}

/// Spatially varying 2D regional weather grid (south-to-north rows, west-to-east columns).
#[derive(Debug, Clone, PartialEq)]
pub struct RegionalWeatherGrid {
    bounds: RegionalWeatherBounds,
    width: usize,
    height: usize,
    cells: Vec<RegionalWeatherCell>,
    cloud_top_m: f32,
    generation: u64,
}

impl RegionalWeatherGrid {
    /// Builds a regional weather grid from a row-major (south-to-north, west-to-east) NEXRAD
    /// reflectivity (`dBZ`) field combined with `base` synoptic conditions.
    #[must_use]
    pub fn from_nexrad_dbz_grid(
        bounds: RegionalWeatherBounds,
        width: usize,
        height: usize,
        dbz_values: &[f32],
        base: WeatherConditions,
        generation: u64,
    ) -> Self {
        let base = base.sanitized();
        let w = width.max(1);
        let h = height.max(1);
        let mut cells = Vec::with_capacity(w.saturating_mul(h));
        for y in 0..h {
            for x in 0..w {
                let raw = dbz_values
                    .get(y.saturating_mul(w).saturating_add(x))
                    .copied()
                    .unwrap_or(0.0);
                cells.push(cell_from_dbz(raw, base));
            }
        }
        Self {
            bounds,
            width: w,
            height: h,
            cells,
            cloud_top_m: base.cloud_top_m,
            generation,
        }
    }

    /// Generates a deterministic mesoscale regional radar & cloud field centred on
    /// `(center_lat_deg, center_lon_deg)` matching `preset`.
    #[must_use]
    pub fn synthetic_for_preset(
        center_lat_deg: f64,
        center_lon_deg: f64,
        half_extent_km: f64,
        preset: WeatherPreset,
        base: WeatherConditions,
        generation: u64,
    ) -> Self {
        const GRID_N: usize = 64;
        let base = base.sanitized();
        let bounds =
            RegionalWeatherBounds::centered_km(center_lat_deg, center_lon_deg, half_extent_km);
        let mut cells = Vec::with_capacity(GRID_N * GRID_N);
        for y in 0..GRID_N {
            let v = (y as f32 + 0.5) / GRID_N as f32;
            for x in 0..GRID_N {
                let u = (x as f32 + 0.5) / GRID_N as f32;
                cells.push(synth_cell_at(u, v, preset, base));
            }
        }
        Self {
            bounds,
            width: GRID_N,
            height: GRID_N,
            cells,
            cloud_top_m: base.cloud_top_m,
            generation,
        }
    }

    /// Geographic bounds covered by the grid.
    #[must_use]
    pub const fn bounds(&self) -> RegionalWeatherBounds {
        self.bounds
    }

    /// Grid width in cells.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Grid height in cells.
    #[must_use]
    pub const fn height(&self) -> usize {
        self.height
    }

    /// Monotonic generation tag bumped when regional data changes.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Bilinearly samples regional weather at `position`, clamping outside the domain edges.
    #[must_use]
    pub fn sample_at(&self, position: &Geodetic) -> RegionalWeatherCell {
        let lat_deg = position.lat_rad.to_degrees();
        let lon_deg = position.lon_rad.to_degrees();
        let d_lat = (self.bounds.max_lat_deg - self.bounds.min_lat_deg).max(1e-6);
        let d_lon = (self.bounds.max_lon_deg - self.bounds.min_lon_deg).max(1e-6);
        let u = ((lon_deg - self.bounds.min_lon_deg) / d_lon).clamp(0.0, 1.0) as f32;
        let v = ((lat_deg - self.bounds.min_lat_deg) / d_lat).clamp(0.0, 1.0) as f32;
        self.sample_uv(u, v)
    }

    /// Packs this grid onto a `256x256` RGBA8 GPU texture (`R` coverage, `G` vertical
    /// development, `B` precipitation/rain-shaft intensity, `A` curl/turbulence).
    #[must_use]
    pub fn pack_rgba8_256(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(GPU_WEATHER_SIZE * GPU_WEATHER_SIZE * 4);
        let inv = 1.0 / GPU_WEATHER_SIZE as f32;
        for y in 0..GPU_WEATHER_SIZE {
            let v = (y as f32 + 0.5) * inv;
            for x in 0..GPU_WEATHER_SIZE {
                let u = (x as f32 + 0.5) * inv;
                let cell = self.sample_uv(u, v);
                let detail = hash_fbm_2d(u * 6.0, v * 6.0);
                let curl = hash_fbm_2d(u * 10.0 + 0.37, v * 10.0 + 0.71);
                let cov = (cell.cloud_coverage + (detail - 0.5) * 0.14).clamp(0.0, 1.0);
                let kind_g = (cell.cloud_type + (detail - 0.5) * 0.16).clamp(0.0, 1.0);
                let rain_b = (cell.precip_intensity + (detail - 0.5) * 0.18).clamp(0.0, 1.0);
                out.push(to_u8(cov));
                out.push(to_u8(kind_g));
                out.push(to_u8(rain_b));
                out.push(to_u8(curl));
            }
        }
        out
    }

    fn sample_uv(&self, u: f32, v: f32) -> RegionalWeatherCell {
        let max_x = self.width.saturating_sub(1);
        let max_y = self.height.saturating_sub(1);
        let fx = u.clamp(0.0, 1.0) * max_x as f32;
        let fy = v.clamp(0.0, 1.0) * max_y as f32;
        let x0 = (fx.floor() as usize).min(max_x);
        let y0 = (fy.floor() as usize).min(max_y);
        let x1 = x0.saturating_add(1).min(max_x);
        let y1 = y0.saturating_add(1).min(max_y);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let c00 = self.cell_at(x0, y0);
        let c10 = self.cell_at(x1, y0);
        let c01 = self.cell_at(x0, y1);
        let c11 = self.cell_at(x1, y1);
        lerp_cell(lerp_cell(c00, c10, tx), lerp_cell(c01, c11, tx), ty)
    }

    fn cell_at(&self, x: usize, y: usize) -> RegionalWeatherCell {
        self.cells
            .get(y.saturating_mul(self.width).saturating_add(x))
            .copied()
            .unwrap_or(RegionalWeatherCell {
                cloud_coverage: 0.0,
                cloud_type: 0.3,
                precip_intensity: 0.0,
                visibility_m: 36_000.0,
                ceiling_m: 1_500.0,
                reflectivity_dbz: 0.0,
            })
    }
}

impl CloudField for RegionalWeatherGrid {
    fn sample(&self, position: &Geodetic, _utc: UtcTime) -> Option<CloudSample> {
        let cell = self.sample_at(position);
        if cell.cloud_coverage <= 0.01 {
            return None;
        }
        let kind = if cell.cloud_type >= 0.72 {
            CloudKind::Convective
        } else if cell.cloud_type >= 0.35 {
            CloudKind::Cumuliform
        } else {
            CloudKind::Stratiform
        };
        Some(CloudSample {
            coverage: cell.cloud_coverage,
            base_m: cell.ceiling_m,
            top_m: self.cloud_top_m.max(cell.ceiling_m + 300.0),
            kind,
        })
    }
}

fn cell_from_dbz(dbz: f32, base: WeatherConditions) -> RegionalWeatherCell {
    let clamped_dbz = if dbz.is_finite() {
        dbz.clamp(0.0, 75.0)
    } else {
        0.0
    };
    let rate = reflectivity_dbz_to_precip_rate_mm_h(clamped_dbz);
    let radar_precip = precip_rate_to_intensity(rate);
    let precip_intensity = radar_precip.max(base.precipitation * 0.35).clamp(0.0, 1.0);
    let conv_t = ((clamped_dbz - 22.0) / 32.0).clamp(0.0, 1.0);
    let base_type: f32 = match base.cloud_kind {
        CloudKind::Stratiform => 0.18,
        CloudKind::Cumuliform | CloudKind::Cirriform => 0.50,
        CloudKind::Convective => 0.78,
    };
    let cov_boost = ((clamped_dbz - 10.0) / 28.0).clamp(0.0, 1.0);
    let cloud_coverage = base
        .cloud_cover
        .max(0.55 + 0.45 * cov_boost)
        .clamp(0.0, 1.0);
    let ceiling_m = (base.cloud_base_m - 220.0 * conv_t).max(200.0);
    let visibility_m = precip_rate_to_visibility_m(rate, base.visibility_m);
    RegionalWeatherCell {
        cloud_coverage,
        cloud_type: base_type.max(conv_t),
        precip_intensity,
        visibility_m,
        ceiling_m,
        reflectivity_dbz: clamped_dbz,
    }
}

fn synth_cell_at(
    u: f32,
    v: f32,
    preset: WeatherPreset,
    base: WeatherConditions,
) -> RegionalWeatherCell {
    let ridge = ((u * 2.4 + v * 1.7) * core::f32::consts::TAU).sin() * 0.5 + 0.5;
    let fbm = hash_fbm_2d(u * 4.5, v * 4.5);
    match preset {
        WeatherPreset::Storm => {
            let core_a = gaussian_blob(u, v, 0.38, 0.58, 0.14);
            let core_b = gaussian_blob(u, v, 0.72, 0.44, 0.18);
            let squall = (1.0 - ((v - (0.35 + 0.30 * u)).abs() / 0.28)).clamp(0.0, 1.0);
            let dbz =
                (18.0 + 18.0 * squall + 28.0 * core_a + 32.0 * core_b + 8.0 * fbm).clamp(0.0, 62.0);
            cell_from_dbz(dbz, base)
        }
        WeatherPreset::Overcast => {
            let band = gaussian_blob(u, v, 0.55, 0.52, 0.28);
            let dbz = (8.0 + 18.0 * band + 10.0 * fbm).clamp(0.0, 34.0);
            cell_from_dbz(dbz, base)
        }
        WeatherPreset::Broken | WeatherPreset::Scattered | WeatherPreset::FairCumulus => {
            let cluster =
                gaussian_blob(u, v, 0.42, 0.56, 0.20) + gaussian_blob(u, v, 0.76, 0.34, 0.16);
            let cov = (base.cloud_cover * (0.55 + 0.75 * ridge * 0.4 + 0.55 * fbm)
                + 0.25 * cluster)
                .clamp(0.0, 1.0);
            let dbz = if preset == WeatherPreset::Broken {
                (14.0 * cluster * fbm).clamp(0.0, 26.0)
            } else {
                0.0
            };
            let rate = reflectivity_dbz_to_precip_rate_mm_h(dbz);
            RegionalWeatherCell {
                cloud_coverage: cov,
                cloud_type: (0.45 + 0.40 * cluster).clamp(0.0, 1.0),
                precip_intensity: (base.precipitation * 0.5 + precip_rate_to_intensity(rate))
                    .clamp(0.0, 1.0),
                visibility_m: precip_rate_to_visibility_m(rate, base.visibility_m),
                ceiling_m: base.cloud_base_m,
                reflectivity_dbz: dbz,
            }
        }
        WeatherPreset::MistyDawn | WeatherPreset::Clear => {
            let cov = (base.cloud_cover * (0.65 + 0.55 * fbm)).clamp(0.0, 1.0);
            RegionalWeatherCell {
                cloud_coverage: cov,
                cloud_type: 0.25,
                precip_intensity: 0.0,
                visibility_m: (base.visibility_m * (0.82 + 0.32 * ridge)).clamp(500.0, 120_000.0),
                ceiling_m: base.cloud_base_m,
                reflectivity_dbz: 0.0,
            }
        }
    }
}

fn gaussian_blob(u: f32, v: f32, cx: f32, cy: f32, sigma: f32) -> f32 {
    let du = u - cx;
    let dv = v - cy;
    let s2 = (sigma * sigma).max(1e-4);
    (-(du * du + dv * dv) / (2.0 * s2)).exp()
}

fn lerp_cell(a: RegionalWeatherCell, b: RegionalWeatherCell, t: f32) -> RegionalWeatherCell {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    RegionalWeatherCell {
        cloud_coverage: mix(a.cloud_coverage, b.cloud_coverage),
        cloud_type: mix(a.cloud_type, b.cloud_type),
        precip_intensity: mix(a.precip_intensity, b.precip_intensity),
        visibility_m: mix(a.visibility_m, b.visibility_m),
        ceiling_m: mix(a.ceiling_m, b.ceiling_m),
        reflectivity_dbz: mix(a.reflectivity_dbz, b.reflectivity_dbz),
    }
}

fn hash_2d(ix: i32, iy: i32) -> f32 {
    let n = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263));
    let m = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((m ^ (m >> 16)) & 0xffff) as f32 / 65_535.0
}

fn value_noise_2d(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_2d(ix, iy);
    let b = hash_2d(ix.wrapping_add(1), iy);
    let c = hash_2d(ix, iy.wrapping_add(1));
    let d = hash_2d(ix.wrapping_add(1), iy.wrapping_add(1));
    let ab = a + (b - a) * sx;
    let cd = c + (d - c) * sx;
    ab + (cd - ab) * sy
}

fn hash_fbm_2d(x: f32, y: f32) -> f32 {
    let n0 = value_noise_2d(x, y);
    let n1 = value_noise_2d(x * 2.03 + 7.1, y * 2.03 + 3.4);
    let n2 = value_noise_2d(x * 4.07 + 1.9, y * 4.07 + 8.6);
    0.57 * n0 + 0.29 * n1 + 0.14 * n2
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests;
