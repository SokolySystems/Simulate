//! Moist and hydrostatic atmospheric thermodynamics, visibility extinction,
//! icing classification, and radar reflectivity conversions.

use mbd_core::{GasComposition, GasSpecies};
use sim_atmosphere::{CLEAR_RADAR_DBZ, DEFAULT_VISIBILITY_M, IcingRegime, PrecipitationKind};

use crate::planet::{PlanetaryAtmosphereSpec, VaporPressureModel};

/// Buck/Tetens saturation vapor pressure over liquid water (`Pa`) at `temp_k`.
#[must_use]
pub fn saturation_vapor_pressure_water_pa(temp_k: f64) -> f64 {
    let t_c = (temp_k - 273.15).clamp(-80.0, 60.0);
    611.21 * libm::exp((18.678 - t_c / 234.5) * (t_c / (257.14 + t_c)))
}

/// Buck/Tetens saturation vapor pressure over ice (`Pa`) at `temp_k`.
#[must_use]
pub fn saturation_vapor_pressure_ice_pa(temp_k: f64) -> f64 {
    let t_c = (temp_k - 273.15).clamp(-100.0, 0.0);
    611.15 * libm::exp((23.036 - t_c / 333.7) * (t_c / (279.82 + t_c)))
}

/// Planetary saturation vapor pressure (`Pa`) for the spec's condensable species.
#[must_use]
pub fn planetary_saturation_vapor_pa(spec: &PlanetaryAtmosphereSpec, temp_k: f64) -> f64 {
    match spec.vapor_model {
        VaporPressureModel::EarthWater => {
            if temp_k >= spec.triple_point_k {
                saturation_vapor_pressure_water_pa(temp_k)
            } else {
                saturation_vapor_pressure_ice_pa(temp_k)
            }
        }
        VaporPressureModel::MarsCo2Dust | VaporPressureModel::VenusDry => 0.0,
        VaporPressureModel::TitanMethane => {
            let t = temp_k.clamp(60.0, 140.0);
            101_325.0 * libm::exp(10.0 * (1.0 - 111.67 / t))
        }
    }
}

/// Relative humidity (`0..=1`) from temperature (`K`) and dewpoint (`K`).
#[must_use]
pub fn relative_humidity_from_t_td(temp_k: f64, dewpoint_k: f64) -> f64 {
    let es = saturation_vapor_pressure_water_pa(temp_k).max(1.0e-6);
    let e = saturation_vapor_pressure_water_pa(dewpoint_k.min(temp_k));
    (e / es).clamp(0.0, 1.0)
}

/// Dewpoint temperature (`K`) from static temperature (`K`) and relative humidity (`0..=1`).
#[must_use]
pub fn dewpoint_from_t_rh(temp_k: f64, rh: f64) -> f64 {
    let t_safe = temp_k.max(40.0);
    let t_c = (t_safe - 273.15).clamp(-220.0, 60.0);
    let rh_clamped = rh.clamp(1.0e-4, 1.0);
    let gamma = libm::log(rh_clamped) + (17.625 * t_c) / (243.04 + t_c);
    let td_c = (243.04 * gamma) / (17.625 - gamma);
    (td_c + 273.15).clamp(35.0, t_safe)
}

/// Stull wet-bulb temperature (`K`) from static temperature (`K`) and RH (`0..=1`).
#[must_use]
pub fn wet_bulb_temp_k(temp_k: f64, rh: f64) -> f64 {
    let tc = temp_k - 273.15;
    let rh_pct = (rh.clamp(0.0, 1.0)) * 100.0;
    let tw_c = tc * libm::atan(0.151_977 * libm::sqrt(rh_pct + 8.313_659))
        + libm::atan(tc + rh_pct)
        - libm::atan(rh_pct - 1.676_331)
        + 0.003_918_38 * libm::pow(rh_pct, 1.5) * libm::atan(0.023_101 * rh_pct)
        - 4.686_035;
    (tw_c + 273.15).min(temp_k)
}

/// Specific humidity `q` (kg vapor / kg moist air) from `spec`, `pressure_pa`, `temp_k`, and `rh`.
#[must_use]
pub fn specific_humidity(
    spec: &PlanetaryAtmosphereSpec,
    pressure_pa: f64,
    temp_k: f64,
    rh: f64,
) -> f64 {
    if spec.condensable_species.is_none() || pressure_pa <= 0.0 {
        return 0.0;
    }
    let eps = spec.dry_gas_constant_j_kg_k / spec.condensable_gas_constant_j_kg_k;
    let es = planetary_saturation_vapor_pa(spec, temp_k);
    let e = (rh.clamp(0.0, 1.0) * es).min(0.95 * pressure_pa);
    (eps * e / (pressure_pa - (1.0 - eps) * e)).clamp(0.0, 0.2)
}

/// Virtual temperature (`K`) accounting for moist vapor buoyancy.
#[must_use]
pub fn virtual_temperature_k(spec: &PlanetaryAtmosphereSpec, temp_k: f64, q: f64) -> f64 {
    let eps_inv = spec.condensable_gas_constant_j_kg_k / spec.dry_gas_constant_j_kg_k - 1.0;
    temp_k * (1.0 + eps_inv * q.clamp(0.0, 0.2))
}

/// Moist air density (`kg/m³`) via ideal-gas virtual temperature.
#[must_use]
pub fn moist_air_density_kg_m3(
    spec: &PlanetaryAtmosphereSpec,
    pressure_pa: f64,
    temp_k: f64,
    rh: f64,
) -> f64 {
    if pressure_pa <= 0.0 || temp_k <= 0.0 {
        return 0.0;
    }
    let q = specific_humidity(spec, pressure_pa, temp_k, rh);
    let tv = virtual_temperature_k(spec, temp_k, q);
    pressure_pa / (spec.dry_gas_constant_j_kg_k * tv)
}

/// Speed of sound (`m/s`) in moist planetary air.
#[must_use]
pub fn moist_speed_of_sound_m_s(
    spec: &PlanetaryAtmosphereSpec,
    pressure_pa: f64,
    temp_k: f64,
    rh: f64,
) -> f64 {
    if temp_k <= 0.0 {
        return 0.0;
    }
    let q = specific_humidity(spec, pressure_pa, temp_k, rh);
    let tv = virtual_temperature_k(spec, temp_k, q);
    libm::sqrt(spec.gamma * spec.dry_gas_constant_j_kg_k * tv)
}

/// Hypsometric pressure (`Pa`) after integrating `dh_m` from `(p_base_pa, tv_base_k)` to `tv_top_k`.
#[must_use]
pub fn hypsometric_step_pa(
    spec: &PlanetaryAtmosphereSpec,
    p_base_pa: f64,
    tv_base_k: f64,
    tv_top_k: f64,
    dh_m: f64,
) -> f64 {
    let mean_tv = (0.5 * (tv_base_k + tv_top_k)).max(1.0);
    p_base_pa * libm::exp(-spec.gravity_m_s2 * dh_m / (spec.dry_gas_constant_j_kg_k * mean_tv))
}

/// Lifting Condensation Level (cloud base AGL, metres) from surface `temp_k` and `dewpoint_k`.
#[must_use]
pub fn lifting_condensation_level_m(temp_k: f64, dewpoint_k: f64) -> f64 {
    ((temp_k - dewpoint_k).max(0.0) * 125.0).clamp(0.0, 6_000.0)
}

/// Builds a [`GasComposition`] reflecting moisture/condensable vapor when available.
#[must_use]
pub fn planetary_composition(
    spec: &PlanetaryAtmosphereSpec,
    temp_k: f64,
    pressure_pa: f64,
    rh: f64,
) -> GasComposition {
    match spec.vapor_model {
        VaporPressureModel::EarthWater if rh > 1.0e-4 && pressure_pa > 1.0 => {
            GasComposition::earth_humid_air(rh.clamp(0.0, 1.0), temp_k.max(50.0), pressure_pa)
                .unwrap_or(spec.dry_composition)
        }
        VaporPressureModel::TitanMethane => {
            let x_ch4 = if rh > 1.0e-4 && pressure_pa > 1.0 {
                (rh.clamp(0.0, 1.0) * planetary_saturation_vapor_pa(spec, temp_k) / pressure_pa)
                    .clamp(0.01, 0.12)
            } else {
                0.05
            };
            GasComposition::from_mole_fractions(&[
                (GasSpecies::N2, 1.0 - x_ch4),
                (GasSpecies::CH4, x_ch4),
            ])
            .unwrap_or(spec.dry_composition)
        }
        _ => spec.dry_composition,
    }
}

/// Koschmieder meteorological visibility (`m`) from cloud/fog LWC, precipitation, and AOD.
#[must_use]
pub fn visibility_from_hydrometeors_m(
    lwc_kg_m3: f64,
    precip_kind: PrecipitationKind,
    precip_rate_mm_h: f64,
    aerosol_optical_depth: f64,
) -> f64 {
    let mut ext_per_m = 3.912 / DEFAULT_VISIBILITY_M;
    // Kunkel (1984) fog/cloud liquid water extinction: beta = 144.7 * LWC_g_m3^0.88 km^-1
    let lwc_g_m3 = (lwc_kg_m3 * 1_000.0).max(0.0);
    if lwc_g_m3 > 1.0e-4 {
        ext_per_m += 0.1447 * libm::pow(lwc_g_m3, 0.88);
    }
    let r = precip_rate_mm_h.max(0.0);
    if r > 0.01 {
        let coeff = match precip_kind {
            PrecipitationKind::Snow | PrecipitationKind::SnowPellets => 0.0022,
            PrecipitationKind::Drizzle | PrecipitationKind::FreezingDrizzle => 0.000_55,
            PrecipitationKind::Dust => 0.0035,
            _ => 0.000_42,
        };
        let exp_r = match precip_kind {
            PrecipitationKind::Snow | PrecipitationKind::SnowPellets => 0.78,
            _ => 0.62,
        };
        ext_per_m += coeff * libm::pow(r, exp_r);
    }
    if aerosol_optical_depth > 0.0 {
        ext_per_m += (aerosol_optical_depth * 0.000_25).min(0.05);
    }
    (3.912 / ext_per_m).clamp(40.0, DEFAULT_VISIBILITY_M)
}

/// Marshall-Palmer / Sekhon-Srivastava radar reflectivity (`dBZ`) from precipitation & LWC.
#[must_use]
pub fn radar_dbz_from_precip(
    kind: PrecipitationKind,
    rate_mm_h: f64,
    lwc_kg_m3: f64,
    iwc_kg_m3: f64,
) -> f64 {
    let r = rate_mm_h.max(0.0);
    if r <= 0.01 && lwc_kg_m3 <= 1.0e-5 && iwc_kg_m3 <= 1.0e-5 {
        return CLEAR_RADAR_DBZ;
    }
    let z_precip = if r > 0.01 {
        match kind {
            PrecipitationKind::Snow | PrecipitationKind::SnowPellets => 400.0 * libm::pow(r, 1.6),
            PrecipitationKind::Hail => 1_800.0 * libm::pow(r, 1.65),
            _ => 200.0 * libm::pow(r, 1.6),
        }
    } else {
        0.0
    };
    let z_cloud = 0.02 * libm::pow((lwc_kg_m3 + iwc_kg_m3) * 1_000.0, 1.4);
    let z_total = (z_precip + z_cloud).max(1.0e-4);
    (10.0 * libm::log10(z_total)).clamp(CLEAR_RADAR_DBZ, 72.0)
}

/// Inverse Z-R estimator: liquid-equivalent precipitation rate (`mm/h`) from radar `dBZ`.
#[must_use]
pub fn precip_rate_from_dbz(dbz: f64, is_snow: bool) -> f64 {
    if !dbz.is_finite() || dbz < 5.0 {
        return 0.0;
    }
    let z = libm::pow(10.0, dbz / 10.0);
    let a = if is_snow { 400.0 } else { 200.0 };
    libm::pow(z / a, 1.0 / 1.6).clamp(0.0, 200.0)
}

/// Classifies icing severity (`0..=1`) and morphology from temperature, LWC, MVD, and precip.
#[must_use]
pub fn classify_icing(
    temp_k: f64,
    lwc_kg_m3: f64,
    mvd_um: f64,
    precip_kind: PrecipitationKind,
) -> (f64, IcingRegime) {
    let t_c = temp_k - 273.15;
    if precip_kind.is_freezing_liquid() && t_c <= 1.0 {
        let sev = (0.65 + (lwc_kg_m3 * 1_000.0) * 0.25).clamp(0.45, 1.0);
        return (sev, IcingRegime::SupercooledLargeDroplet);
    }
    if !(t_c > -40.0 && t_c < 0.5 && lwc_kg_m3 > 1.0e-5) {
        return (0.0, IcingRegime::None);
    }
    let lwc_g_m3 = lwc_kg_m3 * 1_000.0;
    let mvd_factor = (mvd_um / 20.0).clamp(0.5, 2.0);
    let sev = (lwc_g_m3 * 0.75 * mvd_factor).clamp(0.05, 1.0);
    let regime = if mvd_um >= 45.0 {
        IcingRegime::SupercooledLargeDroplet
    } else if t_c >= -3.0 {
        IcingRegime::Glaze
    } else if t_c >= -10.0 {
        IcingRegime::Mixed
    } else {
        IcingRegime::Rime
    };
    (sev, regime)
}
