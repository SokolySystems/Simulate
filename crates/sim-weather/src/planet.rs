//! Planetary atmosphere definitions enabling Earth weather today and
//! extensible weather fields on Mars, Venus, Titan, or custom worlds.

use mbd_core::{GasComposition, GasSpecies};
use sim_geo::BodyEllipsoid;

/// Condensable vapor thermodynamics law for a planetary atmosphere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VaporPressureModel {
    /// Earth water vapor (`H2O`) over liquid & ice (Buck/Tetens).
    EarthWater,
    /// Martian trace `CO2` sublimation & dust-lofted dry thermodynamics.
    MarsCo2Dust,
    /// Titan nitrogen-methane (`N2 + CH4`) cryogenic vapor pressure.
    TitanMethane,
    /// Venusian sulfuric/supercritical dry `CO2` atmosphere.
    VenusDry,
}

/// Physical constants describing any celestial body's weather-bearing atmosphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanetaryAtmosphereSpec {
    /// Reference ellipsoid and spin rate.
    pub body: BodyEllipsoid,
    /// Human-readable body name.
    pub name: &'static str,
    /// Dry gas specific constant, `J/(kg*K)`.
    pub dry_gas_constant_j_kg_k: f64,
    /// Condensable species specific gas constant, `J/(kg*K)`.
    pub condensable_gas_constant_j_kg_k: f64,
    /// Specific heat ratio `cp / cv`.
    pub gamma: f64,
    /// Standard surface gravitational acceleration, `m/s²`.
    pub gravity_m_s2: f64,
    /// Planetary angular rotation rate, `rad/s`.
    pub coriolis_omega_rad_s: f64,
    /// Datum surface pressure, `Pa`.
    pub reference_pressure_pa: f64,
    /// Datum surface temperature, `K`.
    pub reference_temperature_k: f64,
    /// Typical convective/tropospheric lapse rate (`dT/dz`, negative upward), `K/m`.
    pub standard_lapse_k_m: f64,
    /// Nominal tropopause altitude above datum, `m`.
    pub tropopause_m: f64,
    /// Nominal stratopause altitude above datum, `m`.
    pub stratopause_m: f64,
    /// Maximum weather modeling ceiling before upper-atmosphere splice, `m`.
    pub weather_ceiling_m: f64,
    /// Condensable species triple-point temperature, `K`.
    pub triple_point_k: f64,
    /// Dry background gas composition.
    pub dry_composition: GasComposition,
    /// Primary condensable weather species, if any.
    pub condensable_species: Option<GasSpecies>,
    /// Saturation vapor pressure formulation.
    pub vapor_model: VaporPressureModel,
}

impl PlanetaryAtmosphereSpec {
    /// Phase-1 standard Earth troposphere/stratosphere specification (`WGS84`).
    pub const EARTH: Self = Self {
        body: BodyEllipsoid::WGS84,
        name: "Earth",
        dry_gas_constant_j_kg_k: 287.052_87,
        condensable_gas_constant_j_kg_k: 461.52,
        gamma: 1.4,
        gravity_m_s2: 9.806_65,
        coriolis_omega_rad_s: 7.292_115_9e-5,
        reference_pressure_pa: 101_325.0,
        reference_temperature_k: 288.15,
        standard_lapse_k_m: -0.0065,
        tropopause_m: 11_000.0,
        stratopause_m: 47_000.0,
        weather_ceiling_m: 60_000.0,
        triple_point_k: 273.16,
        dry_composition: GasComposition::earth_dry_air(),
        condensable_species: Some(GasSpecies::H2O),
        vapor_model: VaporPressureModel::EarthWater,
    };

    /// Mars `CO2` + dust storm specification (`MARS_IAU`).
    pub const MARS: Self = Self {
        body: BodyEllipsoid::MARS_IAU,
        name: "Mars",
        dry_gas_constant_j_kg_k: 191.84,
        condensable_gas_constant_j_kg_k: 188.92,
        gamma: 1.294,
        gravity_m_s2: 3.720_76,
        coriolis_omega_rad_s: 7.088_218e-5,
        reference_pressure_pa: 610.0,
        reference_temperature_k: 214.0,
        standard_lapse_k_m: -0.0022,
        tropopause_m: 40_000.0,
        stratopause_m: 70_000.0,
        weather_ceiling_m: 110_000.0,
        triple_point_k: 216.55,
        dry_composition: GasComposition::mars_air(),
        condensable_species: None,
        vapor_model: VaporPressureModel::MarsCo2Dust,
    };

    /// Titan cryogenic nitrogen-methane weather specification (methane cycle).
    pub const TITAN: Self = Self {
        body: BodyEllipsoid {
            semi_major_m: 2_574_730.0,
            flattening: 0.0,
            mu_m3_s2: 8.978_138_2e12,
            omega_rad_s: 4.560_7e-6,
            j2: 0.0,
        },
        name: "Titan",
        dry_gas_constant_j_kg_k: 290.0,
        condensable_gas_constant_j_kg_k: 518.28,
        gamma: 1.4,
        gravity_m_s2: 1.352,
        coriolis_omega_rad_s: 4.560_7e-6,
        reference_pressure_pa: 146_700.0,
        reference_temperature_k: 93.7,
        standard_lapse_k_m: -0.001_35,
        tropopause_m: 42_000.0,
        stratopause_m: 85_000.0,
        weather_ceiling_m: 120_000.0,
        triple_point_k: 90.69,
        dry_composition: GasComposition::earth_dry_air(),
        condensable_species: Some(GasSpecies::CH4),
        vapor_model: VaporPressureModel::TitanMethane,
    };

    /// Venus dense `CO2` super-rotating atmosphere specification.
    pub const VENUS: Self = Self {
        body: BodyEllipsoid {
            semi_major_m: 6_051_800.0,
            flattening: 0.0,
            mu_m3_s2: 3.248_585_92e14,
            omega_rad_s: -2.992_4e-7,
            j2: 0.0,
        },
        name: "Venus",
        dry_gas_constant_j_kg_k: 188.9,
        condensable_gas_constant_j_kg_k: 188.9,
        gamma: 1.28,
        gravity_m_s2: 8.87,
        coriolis_omega_rad_s: -2.992_4e-7,
        reference_pressure_pa: 9_210_000.0,
        reference_temperature_k: 737.0,
        standard_lapse_k_m: -0.0077,
        tropopause_m: 58_000.0,
        stratopause_m: 90_000.0,
        weather_ceiling_m: 110_000.0,
        triple_point_k: 216.55,
        dry_composition: GasComposition::venus_air(),
        condensable_species: None,
        vapor_model: VaporPressureModel::VenusDry,
    };

    /// Coriolis parameter `f = 2 * Omega * sin(lat)` in `rad/s`.
    #[must_use]
    pub fn coriolis_f(&self, lat_rad: f64) -> f64 {
        2.0 * self.coriolis_omega_rad_s * libm::sin(lat_rad)
    }

    /// Approximate isothermal scale height `R * T_ref / g`, metres.
    #[must_use]
    pub fn scale_height_m(&self) -> f64 {
        self.dry_gas_constant_j_kg_k * self.reference_temperature_k / self.gravity_m_s2
    }

    /// Resolves a built-in planetary spec from its reference ellipsoid, defaulting to Earth.
    #[must_use]
    pub fn for_body(body: &BodyEllipsoid) -> Self {
        if *body == BodyEllipsoid::MARS_IAU {
            Self::MARS
        } else {
            Self::EARTH
        }
    }
}
