//! Hydrostatic reference atmospheres for Venus (VIRA) and Titan (Yelle).

use glam::DVec3;
use mbd_core::{AmbientGas, GasComposition, GasSpecies};
use sim_geo::{Geodetic, UtcTime};

use crate::content::{feed_f64s, feed_kind};
use crate::{
    AtmosphereContent, AtmosphereError, AtmosphereField, AtmosphereSample, COSMIC_BACKGROUND_K,
    DEFAULT_VISIBILITY_M, VacuumAtmosphere, WeatherState,
};

#[cfg(test)]
mod tests;

const VENUS_LAYERS_TOP_M: f64 = 160_000.0;
const VENUS_FADE_START_M: f64 = 220_000.0;
const VENUS_VACUUM_FLOOR_M: f64 = 250_000.0;

const TITAN_LAYERS_TOP_M: f64 = 500_000.0;
const TITAN_FADE_START_M: f64 = 1_100_000.0;
const TITAN_VACUUM_FLOOR_M: f64 = 1_200_000.0;

struct Node {
    height_m: f64,
    temperature_k: f64,
    pressure_pa: f64,
    density_kg_m3: f64,
}

const fn node(height_km: f64, temperature_k: f64, pressure_pa: f64, density_kg_m3: f64) -> Node {
    Node {
        height_m: height_km * 1_000.0,
        temperature_k,
        pressure_pa,
        density_kg_m3,
    }
}

/// VIRA low-latitude Venusian reference profile (`0 .. 160 km`).
const VENUS_VIRA: [Node; 11] = [
    node(0.0, 737.0, 9.210e6, 65.0),
    node(10.0, 658.0, 4.740e6, 37.5),
    node(20.0, 577.0, 2.250e6, 20.3),
    node(35.0, 456.0, 6.060e5, 6.95),
    node(48.0, 366.0, 1.370e5, 1.96),
    node(60.0, 263.0, 2.360e4, 0.469),
    node(70.0, 230.0, 3.690e3, 8.39e-2),
    node(85.0, 180.0, 1.490e2, 4.33e-3),
    node(100.0, 175.0, 2.660, 7.95e-5),
    node(130.0, 200.0, 2.800e-3, 7.31e-8),
    node(160.0, 250.0, 1.200e-5, 2.50e-10),
];

/// Yelle Titan engineering profile (`0 .. 500 km`).
const TITAN_YELLE: [Node; 10] = [
    node(0.0, 93.7, 1.467e5, 5.42),
    node(10.0, 81.8, 9.310e4, 3.94),
    node(25.0, 72.5, 4.320e4, 2.06),
    node(42.0, 70.4, 1.350e4, 0.665),
    node(70.0, 95.0, 1.750e3, 6.38e-2),
    node(120.0, 152.0, 8.600e1, 1.96e-3),
    node(200.0, 168.0, 3.200, 6.60e-5),
    node(300.0, 175.0, 1.150e-1, 2.28e-6),
    node(400.0, 175.0, 6.200e-3, 1.23e-7),
    node(500.0, 175.0, 4.100e-4, 8.12e-9),
];

/// Continuous Venus atmosphere (`0 .. 250 km`) based on VIRA (`96.5% CO2 / 3.5% N2`),
/// including zonal super-rotation wind and sulfuric-acid cloud-deck visibility (`48 .. 70 km`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VenusAtmosphere {
    /// Whether the parametric zonal super-rotation wind profile is included.
    pub include_super_rotation: bool,
}

impl Default for VenusAtmosphere {
    fn default() -> Self {
        Self::new()
    }
}

impl VenusAtmosphere {
    /// Venus VIRA atmosphere with zonal super-rotation wind enabled.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            include_super_rotation: true,
        }
    }

    /// Venus VIRA atmosphere with still air.
    #[must_use]
    pub const fn still() -> Self {
        Self {
            include_super_rotation: false,
        }
    }
}

impl AtmosphereContent for VenusAtmosphere {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "venus-vira-v1");
        f(&[u8::from(self.include_super_rotation)]);
        feed_nodes(&VENUS_VIRA, f);
    }
}

impl AtmosphereField for VenusAtmosphere {
    fn sample(
        &self,
        position: &Geodetic,
        _utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let h_m = position.height_m;
        if h_m < -5_000.0 {
            return Err(AtmosphereError::OutOfRange {
                geopotential_m: h_m,
                floor_m: -5_000.0,
                ceiling_m: VENUS_VACUUM_FLOOR_M,
            });
        }
        if h_m >= VENUS_VACUUM_FLOOR_M {
            return Ok(VacuumAtmosphere::SAMPLE);
        }
        let comp = GasComposition::venus_air();
        let (t_k, p_pa, rho_raw) =
            interpolate_column(&VENUS_VIRA, h_m, VENUS_LAYERS_TOP_M, 19_000.0);
        let rem = smooth_fade(h_m, VENUS_FADE_START_M, VENUS_VACUUM_FLOOR_M);
        let sound = sound_speed_from_comp(t_k, p_pa, comp, 330.0);
        // Super-rotation peaks near cloud top (~65 km, retrograde -> westward = negative East).
        let wind_east = if self.include_super_rotation {
            let jet = (-((h_m - 65_000.0) / 22_000.0).powi(2)).exp();
            rem * (-100.0 * jet)
        } else {
            0.0
        };
        let visibility_m = if (48_000.0..=70_000.0).contains(&h_m) {
            2_500.0
        } else {
            DEFAULT_VISIBILITY_M
        };
        Ok(AtmosphereSample {
            temperature_k: COSMIC_BACKGROUND_K + rem * (t_k - COSMIC_BACKGROUND_K),
            pressure_pa: rem * p_pa,
            density_kg_m3: rem * rho_raw,
            speed_of_sound_m_s: rem * sound,
            wind_ned_m_s: DVec3::new(0.0, wind_east, 0.0),
            composition: comp,
            weather: WeatherState {
                visibility_m,
                ..WeatherState::CLEAR
            },
        })
    }
}

/// Continuous Titan atmosphere (`0 .. 1,200 km`) based on Yelle (`95% N2 / 5% CH4`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TitanAtmosphere {
    wind_ned_m_s: DVec3,
}

impl TitanAtmosphere {
    /// Still Titan N₂/CH₄ atmosphere.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            wind_ned_m_s: DVec3::ZERO,
        }
    }

    /// Titan atmosphere with uniform `wind_ned_m_s` (m/s).
    #[must_use]
    pub const fn with_wind(wind_ned_m_s: DVec3) -> Self {
        Self { wind_ned_m_s }
    }
}

impl AtmosphereContent for TitanAtmosphere {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "titan-yelle-v1");
        feed_f64s(f, &self.wind_ned_m_s.to_array());
        feed_nodes(&TITAN_YELLE, f);
    }
}

impl AtmosphereField for TitanAtmosphere {
    fn sample(
        &self,
        position: &Geodetic,
        _utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let h_m = position.height_m;
        if h_m < -2_000.0 {
            return Err(AtmosphereError::OutOfRange {
                geopotential_m: h_m,
                floor_m: -2_000.0,
                ceiling_m: TITAN_VACUUM_FLOOR_M,
            });
        }
        if h_m >= TITAN_VACUUM_FLOOR_M {
            return Ok(VacuumAtmosphere::SAMPLE);
        }
        let comp =
            GasComposition::from_mole_fractions(&[(GasSpecies::N2, 0.95), (GasSpecies::CH4, 0.05)])
                .unwrap_or_else(|_| GasComposition::earth_dry_air());
        let (t_k, p_pa, rho_raw) =
            interpolate_column(&TITAN_YELLE, h_m, TITAN_LAYERS_TOP_M, 52_000.0);
        let rem = smooth_fade(h_m, TITAN_FADE_START_M, TITAN_VACUUM_FLOOR_M);
        let sound = sound_speed_from_comp(t_k, p_pa, comp, 195.0);
        Ok(AtmosphereSample {
            temperature_k: COSMIC_BACKGROUND_K + rem * (t_k - COSMIC_BACKGROUND_K),
            pressure_pa: rem * p_pa,
            density_kg_m3: rem * rho_raw,
            speed_of_sound_m_s: rem * sound,
            wind_ned_m_s: rem * self.wind_ned_m_s,
            composition: comp,
            weather: WeatherState::CLEAR,
        })
    }
}

fn feed_nodes(nodes: &[Node], f: &mut dyn FnMut(&[u8])) {
    for n in nodes {
        feed_f64s(
            f,
            &[n.height_m, n.temperature_k, n.pressure_pa, n.density_kg_m3],
        );
    }
}

fn interpolate_column(
    nodes: &[Node],
    h_m: f64,
    layers_top_m: f64,
    thermo_scale_h_m: f64,
) -> (f64, f64, f64) {
    let first = match nodes.first() {
        Some(n) => n,
        None => return (COSMIC_BACKGROUND_K, 0.0, 0.0),
    };
    let last = match nodes.last() {
        Some(n) => n,
        None => return (COSMIC_BACKGROUND_K, 0.0, 0.0),
    };
    if h_m <= first.height_m {
        let factor = ((first.height_m - h_m) / thermo_scale_h_m).exp();
        return (
            first.temperature_k,
            first.pressure_pa * factor,
            first.density_kg_m3 * factor,
        );
    }
    if h_m >= layers_top_m {
        let factor = (-(h_m - last.height_m) / thermo_scale_h_m).exp();
        return (
            last.temperature_k,
            last.pressure_pa * factor,
            last.density_kg_m3 * factor,
        );
    }
    for pair in nodes.windows(2) {
        if let [a, b] = pair
            && h_m <= b.height_m
        {
            let frac = (h_m - a.height_m) / (b.height_m - a.height_m);
            let t = a.temperature_k + frac * (b.temperature_k - a.temperature_k);
            let p = a.pressure_pa * (b.pressure_pa / a.pressure_pa).powf(frac);
            let rho = a.density_kg_m3 * (b.density_kg_m3 / a.density_kg_m3).powf(frac);
            return (t, p, rho);
        }
    }
    (last.temperature_k, last.pressure_pa, last.density_kg_m3)
}

fn sound_speed_from_comp(t_k: f64, p_pa: f64, comp: GasComposition, fallback: f64) -> f64 {
    let p_eff = p_pa.max(1.0e-6);
    AmbientGas::from_state_and_composition(p_eff, t_k, comp)
        .map_or(fallback, |gas| gas.sound_speed_m_s)
}

fn smooth_fade(h_m: f64, start_m: f64, floor_m: f64) -> f64 {
    if h_m <= start_m {
        return 1.0;
    }
    let left = ((floor_m - h_m) / (floor_m - start_m)).clamp(0.0, 1.0);
    left * left * (3.0 - 2.0 * left)
}
