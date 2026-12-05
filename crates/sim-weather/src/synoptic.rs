//! Synoptic-scale global 60-layer baroclinic atmosphere: Rossby-wave pressure
//! systems, frontal boundaries, Ekman planetary boundary-layer wind veering,
//! jet streams, and Richardson-number Clear-Air Turbulence (CAT).

use glam::DVec3;
use sim_atmosphere::{CloudKind, CloudLayerSample, CloudSample, PrecipitationKind};
use sim_geo::{Geodetic, UtcTime};

use crate::planet::PlanetaryAtmosphereSpec;
use crate::thermo::{
    dewpoint_from_t_rh, hypsometric_step_pa, specific_humidity, virtual_temperature_k,
};

/// Synoptic baroclinic wave configuration for global background weather.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynopticConfig {
    /// Amplitude of planetary Rossby sea-level pressure perturbations, pascals.
    pub slp_amplitude_pa: f64,
    /// Peak zonal jet-stream core speed near 10.5 km MSL, m/s.
    pub jet_core_m_s: f64,
    /// Surface base relative humidity (`0..=1`).
    pub base_humidity: f64,
    /// Surface aerosol optical depth (haze/dust).
    pub base_aerosol_od: f64,
    /// Uniform surface pressure offset (hPa relative to standard), pascals.
    pub qnh_bias_pa: f64,
    /// Uniform surface temperature bias from standard, kelvin.
    pub temp_bias_k: f64,
    /// Planetary Rossby wave phase speed, deg lon / hour.
    pub wave_drift_deg_per_h: f64,
    /// Reference epoch for wave drift, Unix seconds.
    pub reference_utc_s: f64,
}

impl Default for SynopticConfig {
    fn default() -> Self {
        Self::CALM_STANDARD
    }
}

impl SynopticConfig {
    /// Zero-perturbation ICAO standard synoptic background.
    pub const CALM_STANDARD: Self = Self {
        slp_amplitude_pa: 0.0,
        jet_core_m_s: 0.0,
        base_humidity: 0.0,
        base_aerosol_od: 0.0,
        qnh_bias_pa: 0.0,
        temp_bias_k: 0.0,
        wave_drift_deg_per_h: 0.0,
        reference_utc_s: 0.0,
    };

    /// Active mid-latitude baroclinic wave with realistic jet streams and fronts.
    pub const ACTIVE_BAROCLINIC: Self = Self {
        slp_amplitude_pa: 1_800.0,
        jet_core_m_s: 44.0,
        base_humidity: 0.62,
        base_aerosol_od: 0.06,
        qnh_bias_pa: 0.0,
        temp_bias_k: 0.0,
        wave_drift_deg_per_h: 0.45,
        reference_utc_s: 0.0,
    };
}

/// Sampled synoptic state at one 4D point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynopticSample {
    /// Static temperature, K.
    pub temperature_k: f64,
    /// Static pressure, Pa.
    pub pressure_pa: f64,
    /// Reduced sea-level pressure, Pa.
    pub sea_level_pressure_pa: f64,
    /// Relative humidity `0..=1`.
    pub relative_humidity: f64,
    /// Dewpoint temperature, K.
    pub dewpoint_k: f64,
    /// 3D wind NED, m/s.
    pub wind_ned_m_s: DVec3,
    /// Clear-air turbulence EDR (`m^(2/3)/s`).
    pub turbulence_edr: f64,
    /// Frontal precipitation rate, `mm/h`.
    pub precip_rate_mm_h: f64,
    /// Frontal precipitation species.
    pub precip_kind: PrecipitationKind,
    /// Aerosol optical depth.
    pub aerosol_optical_depth: f64,
}

/// Evaluates the 60-layer synoptic baroclinic field for `spec` at `(pos, utc)`.
#[must_use]
pub fn sample_synoptic(
    spec: &PlanetaryAtmosphereSpec,
    cfg: &SynopticConfig,
    pos: &Geodetic,
    utc: UtcTime,
) -> SynopticSample {
    let dt_h = (utc.unix_seconds() - cfg.reference_utc_s) / 3_600.0;
    let lon_shift = (cfg.wave_drift_deg_per_h * dt_h).to_radians();
    let lat = pos.lat_rad;
    let lon = pos.lon_rad - lon_shift;
    let h = pos.height_m;

    let (slp_pa, dslp_dlat, dslp_dlon, front_band) = rossby_pressure_field(spec, cfg, lat, lon);
    let t_sfc = surface_temperature_k(spec, cfg, lat, front_band);
    let rh = column_humidity(cfg, h, front_band);
    let (temp_k, pressure_pa) = integrate_column_tp(spec, t_sfc, slp_pa, rh, h);
    let dewpoint_k = dewpoint_from_t_rh(temp_k, rh);

    let (wind_ned_m_s, turbulence_edr) =
        synoptic_wind_and_cat(spec, cfg, pos, dslp_dlat, dslp_dlon, front_band, temp_k);
    let (precip_kind, precip_rate_mm_h) = frontal_precip(cfg, front_band, h, temp_k);

    SynopticSample {
        temperature_k: temp_k,
        pressure_pa,
        sea_level_pressure_pa: slp_pa,
        relative_humidity: rh,
        dewpoint_k,
        wind_ned_m_s,
        turbulence_edr,
        precip_rate_mm_h,
        precip_kind,
        aerosol_optical_depth: cfg.base_aerosol_od,
    }
}

/// Evaluates multi-layer synoptic frontal and cirrus cloud decks at `(pos, utc)`.
#[must_use]
pub fn synoptic_cloud_layers(
    spec: &PlanetaryAtmosphereSpec,
    cfg: &SynopticConfig,
    pos: &Geodetic,
    utc: UtcTime,
) -> Vec<CloudLayerSample> {
    if cfg.slp_amplitude_pa <= 10.0 && cfg.base_humidity <= 0.1 {
        return Vec::new();
    }
    let dt_h = (utc.unix_seconds() - cfg.reference_utc_s) / 3_600.0;
    let lon = pos.lon_rad - (cfg.wave_drift_deg_per_h * dt_h).to_radians();
    let (_, _, _, front_band) = rossby_pressure_field(spec, cfg, pos.lat_rad, lon);
    let mut layers = Vec::new();
    if front_band > 0.25 {
        let cov = ((front_band - 0.25) / 0.75).clamp(0.15, 0.92) as f32;
        layers.push(CloudLayerSample {
            layer: CloudSample {
                coverage: cov,
                base_m: 1_100.0,
                top_m: 3_600.0,
                kind: CloudKind::Stratiform,
            },
            density_kg_m3: 0.000_32 * cov,
            ice_fraction: 0.15,
            precipitation_shaft: if front_band > 0.65 { 0.4 } else { 0.0 },
            darkness: 0.35 * cov,
        });
    }
    let jet_band = libm::sin(2.0 * pos.lat_rad).abs();
    if cfg.jet_core_m_s > 15.0 && jet_band > 0.55 {
        let cov = ((jet_band - 0.55) / 0.45 * 0.65).clamp(0.1, 0.65) as f32;
        layers.push(CloudLayerSample::from_sample(CloudSample {
            coverage: cov,
            base_m: 8_800.0,
            top_m: 10_600.0,
            kind: CloudKind::Cirriform,
        }));
    }
    layers
}

fn rossby_pressure_field(
    spec: &PlanetaryAtmosphereSpec,
    cfg: &SynopticConfig,
    lat: f64,
    lon: f64,
) -> (f64, f64, f64, f64) {
    let base_p = spec.reference_pressure_pa + cfg.qnh_bias_pa;
    if cfg.slp_amplitude_pa.abs() < 1.0e-3 {
        return (base_p, 0.0, 0.0, 0.0);
    }
    // Wavenumber-4 Rossby mid-latitude storm track peaking around 45 deg latitude.
    let midlat_env = libm::sin(2.0 * lat).powi(2);
    let d_env_dlat = 2.0 * libm::sin(2.0 * lat) * 2.0 * libm::cos(2.0 * lat);
    let phase = 4.0 * lon + 1.2 * lat.abs();
    let wave = libm::cos(phase);
    let slp = base_p + cfg.slp_amplitude_pa * midlat_env * wave;
    let dslp_dlat = cfg.slp_amplitude_pa
        * (d_env_dlat * wave - midlat_env * 1.2 * lat.signum() * libm::sin(phase));
    let dslp_dlon = -cfg.slp_amplitude_pa * midlat_env * 4.0 * libm::sin(phase);
    let front_band = ((-wave) * midlat_env).clamp(0.0, 1.0);
    (slp, dslp_dlat, dslp_dlon, front_band)
}

fn surface_temperature_k(
    spec: &PlanetaryAtmosphereSpec,
    cfg: &SynopticConfig,
    lat: f64,
    front_band: f64,
) -> f64 {
    let lat_cooling = if cfg.slp_amplitude_pa > 1.0 || cfg.jet_core_m_s > 1.0 {
        -18.0 * libm::sin(lat).powi(2) + 8.0 * libm::cos(lat).powi(2)
    } else {
        0.0
    };
    (spec.reference_temperature_k + cfg.temp_bias_k + lat_cooling + 3.5 * front_band).max(50.0)
}

fn column_humidity(cfg: &SynopticConfig, h_m: f64, front_band: f64) -> f64 {
    let tropo_decay = (-h_m.max(0.0) / 8_500.0).exp();
    let boost = 0.28 * front_band;
    ((cfg.base_humidity + boost) * tropo_decay).clamp(0.0, 0.98)
}

fn integrate_column_tp(
    spec: &PlanetaryAtmosphereSpec,
    t_sfc: f64,
    p_sfc: f64,
    rh_local: f64,
    alt_m: f64,
) -> (f64, f64) {
    if alt_m.abs() < 0.05 {
        return (t_sfc, p_sfc);
    }
    let steps = 12_usize;
    let dh = alt_m / steps as f64;
    let mut t_cur = t_sfc;
    let mut p_cur = p_sfc;
    for i in 0..steps {
        let h0 = i as f64 * dh;
        let h1 = h0 + dh;
        let t0 = temperature_at_height(spec, t_sfc, h0);
        let t1 = temperature_at_height(spec, t_sfc, h1);
        let q0 = specific_humidity(spec, p_cur, t0, rh_local);
        let tv0 = virtual_temperature_k(spec, t0, q0);
        let tv1 = virtual_temperature_k(spec, t1, q0);
        p_cur = hypsometric_step_pa(spec, p_cur, tv0, tv1, dh);
        t_cur = t1;
    }
    (t_cur.max(40.0), p_cur.max(1.0e-6))
}

fn temperature_at_height(spec: &PlanetaryAtmosphereSpec, t_sfc: f64, h_m: f64) -> f64 {
    let floor_k = (spec.reference_temperature_k * 0.65).min(120.0);
    if h_m <= spec.tropopause_m {
        return (t_sfc + spec.standard_lapse_k_m * h_m).max(floor_k);
    }
    let t_trop = (t_sfc + spec.standard_lapse_k_m * spec.tropopause_m).max(floor_k);
    if h_m <= 20_000.0 {
        return t_trop;
    }
    let strat_end = spec.stratopause_m.min(32_000.0);
    if h_m <= strat_end {
        return t_trop + 0.001_0 * (h_m - 20_000.0);
    }
    let t_32 = t_trop + 0.001_0 * (strat_end - 20_000.0);
    if h_m <= spec.stratopause_m {
        return t_32 + 0.002_8 * (h_m - strat_end);
    }
    let t_stratopause = t_32 + 0.002_8 * (spec.stratopause_m - strat_end);
    (t_stratopause - 0.002_8 * (h_m - spec.stratopause_m)).max(floor_k)
}

fn synoptic_wind_and_cat(
    spec: &PlanetaryAtmosphereSpec,
    cfg: &SynopticConfig,
    pos: &Geodetic,
    dslp_dlat: f64,
    dslp_dlon: f64,
    front_band: f64,
    temp_k: f64,
) -> (DVec3, f64) {
    let r_mean = spec.body.mean_radius_m();
    let cos_lat = libm::cos(pos.lat_rad).abs().max(0.15);
    let rho = (spec.reference_pressure_pa / (spec.dry_gas_constant_j_kg_k * temp_k)).max(0.01);
    let f_raw = spec.coriolis_f(pos.lat_rad);
    let f_safe = if f_raw.abs() < 2.0e-5 {
        2.0e-5 * if pos.lat_rad >= 0.0 { 1.0 } else { -1.0 }
    } else {
        f_raw
    };
    let dp_dy = dslp_dlat / r_mean;
    let dp_dx = dslp_dlon / (r_mean * cos_lat);
    let u_geo = (-dp_dy / (rho * f_safe)).clamp(-35.0, 35.0);
    let v_geo = (dp_dx / (rho * f_safe)).clamp(-35.0, 35.0);

    // Thermal-wind polar/subtropical jet around 10.5 km MSL.
    let jet_lat = libm::sin(2.0 * pos.lat_rad).abs();
    let jet_vert = libm::exp(-((pos.height_m - 10_500.0) / 2_600.0).powi(2));
    let u_jet = cfg.jet_core_m_s * jet_lat * jet_vert;
    let u_free = u_geo + u_jet;
    let v_free = v_geo + 0.15 * u_jet * front_band;

    // Ekman spiral in the Planetary Boundary Layer (0..1,100 m AGL).
    let (v_north, u_east) = ekman_pbl_wind(v_free, u_free, pos.height_m, pos.lat_rad >= 0.0);

    // Clear-Air Turbulence via Richardson-number shear proxy in jet core & fronts.
    let du_dz_proxy = (cfg.jet_core_m_s * jet_lat / 2_600.0)
        * (2.0 * ((pos.height_m - 10_500.0).abs() / 2_600.0) * jet_vert);
    let ri_proxy = 0.012 / du_dz_proxy.powi(2).max(1.0e-6);
    let cat_edr = if ri_proxy < 0.25 {
        ((0.25 - ri_proxy) * 0.95).clamp(0.0, 0.45)
    } else {
        0.0
    };
    (DVec3::new(v_north, u_east, 0.0), cat_edr)
}

fn ekman_pbl_wind(v_free: f64, u_free: f64, height_m: f64, northern: bool) -> (f64, f64) {
    const PBL_TOP_M: f64 = 1_100.0;
    if height_m >= PBL_TOP_M {
        return (v_free, u_free);
    }
    let h_frac = (height_m / PBL_TOP_M).clamp(0.0, 1.0);
    let speed_factor = 0.52 + 0.48 * h_frac.sqrt();
    // Surface wind backs toward low pressure by ~22 deg in NH, veers in SH.
    let cross_angle = 0.38 * (1.0 - h_frac) * if northern { 1.0 } else { -1.0 };
    let (s, c) = libm::sincos(cross_angle);
    let v_rot = v_free * c - u_free * s;
    let u_rot = v_free * s + u_free * c;
    (v_rot * speed_factor, u_rot * speed_factor)
}

fn frontal_precip(
    cfg: &SynopticConfig,
    front_band: f64,
    height_m: f64,
    temp_k: f64,
) -> (PrecipitationKind, f64) {
    if cfg.slp_amplitude_pa < 200.0 || front_band < 0.62 || height_m > 4_200.0 {
        return (PrecipitationKind::None, 0.0);
    }
    let rate = ((front_band - 0.62) / 0.38 * 5.5).clamp(0.0, 8.0);
    let kind = if temp_k < 272.15 {
        PrecipitationKind::Snow
    } else {
        PrecipitationKind::Rain
    };
    (kind, rate)
}
