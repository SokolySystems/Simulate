use glam::DVec3;
use mbd_core::{AmbientGas, GasComposition};
use sim_geo::{Geodetic, UtcTime};

use crate::content::{AtmosphereContent, feed_f64s, feed_kind};
use crate::{WeatherState, geometric_to_geopotential_m, isa_at_geopotential};

#[cfg(test)]
mod tests;

/// Why an atmosphere sample is unavailable.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AtmosphereError {
    /// The height lies outside the modelled layers.
    #[error(
        "geopotential height {geopotential_m} m is outside the model's {floor_m}..={ceiling_m} m"
    )]
    OutOfRange {
        /// Requested geopotential height, metres.
        geopotential_m: f64,
        /// Lowest supported height, metres.
        floor_m: f64,
        /// Highest supported height, metres.
        ceiling_m: f64,
    },
    /// A space-weather index table failed to resolve activity for the requested time.
    #[error("space-weather index lookup failed: {0}")]
    SpaceWeather(#[from] world_thermosphere::space_weather::SpaceWeatherError),
    /// The NRLMSISE-00 thermosphere model rejected the query or failed numerically.
    #[error("thermosphere model failed: {0}")]
    Thermosphere(#[from] world_thermosphere::ThermosphereError),
}

/// Air state at one point and instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtmosphereSample {
    /// Static air temperature, kelvin.
    pub temperature_k: f64,
    /// Static pressure, pascals.
    pub pressure_pa: f64,
    /// Air density, kg/m³.
    pub density_kg_m3: f64,
    /// Speed of sound, m/s.
    pub speed_of_sound_m_s: f64,
    /// Wind velocity (where the air moves toward), north-east-down, m/s.
    pub wind_ned_m_s: DVec3,
    /// Chemical species mole fractions of the sampled gas mixture.
    pub composition: GasComposition,
    /// Instantaneous local weather, turbulence, icing, and aerosol state.
    pub weather: WeatherState,
}

impl AtmosphereSample {
    /// Builds the multi-species [`AmbientGas`] matching this sample, delegating
    /// kinetic viscosity and mean free path to `mbd-core` so gas kinetics live
    /// in a single place across the simulator and subsystem models.
    #[must_use]
    pub fn ambient_gas(&self) -> AmbientGas {
        if self.density_kg_m3 <= 0.0
            || self.pressure_pa <= 0.0
            || self.temperature_k <= 0.0
            || self.composition.is_empty()
        {
            return AmbientGas::VACUUM;
        }
        let Ok(mut gas) = AmbientGas::from_state_and_composition(
            self.pressure_pa,
            self.temperature_k,
            self.composition,
        ) else {
            return AmbientGas::VACUUM;
        };
        gas.density_kg_m3 = self.density_kg_m3;
        gas.sound_speed_m_s = self.speed_of_sound_m_s;
        gas
    }

    /// Standard ICAO pressure altitude corresponding to [`Self::pressure_pa`], metres.
    #[must_use]
    pub fn pressure_altitude_m(&self) -> f64 {
        const P0: f64 = 101_325.0;
        const T0: f64 = 288.15;
        const L: f64 = 0.0065;
        const EXP: f64 = 0.190_263_236_5;
        const P_TROP: f64 = 22_632.06;
        const SCALE_STRAT_M: f64 = 6_341.62;
        if !self.pressure_pa.is_finite() || self.pressure_pa <= 0.0 {
            return 0.0;
        }
        if self.pressure_pa >= P_TROP {
            (T0 / L) * (1.0 - (self.pressure_pa / P0).powf(EXP))
        } else {
            11_000.0 - SCALE_STRAT_M * (self.pressure_pa / P_TROP).ln()
        }
    }

    /// Standard ICAO density altitude corresponding to [`Self::density_kg_m3`], metres.
    #[must_use]
    pub fn density_altitude_m(&self) -> f64 {
        const RHO0: f64 = 1.225;
        const T0: f64 = 288.15;
        const L: f64 = 0.0065;
        const EXP: f64 = 0.234_969_135;
        const RHO_TROP: f64 = 0.363_918;
        const SCALE_STRAT_M: f64 = 6_341.62;
        if !self.density_kg_m3.is_finite() || self.density_kg_m3 <= 0.0 {
            return 0.0;
        }
        if self.density_kg_m3 >= RHO_TROP {
            (T0 / L) * (1.0 - (self.density_kg_m3 / RHO0).powf(EXP))
        } else {
            11_000.0 - SCALE_STRAT_M * (self.density_kg_m3 / RHO_TROP).ln()
        }
    }

    /// Temperature deviation from ICAO ISA at orthometric altitude `msl_m`, kelvin.
    #[must_use]
    pub fn isa_deviation_k(&self, msl_m: f64) -> f64 {
        isa_at_geopotential(geometric_to_geopotential_m(msl_m))
            .map_or(0.0, |isa| self.temperature_k - isa.temperature_k)
    }
}

/// A 4D atmosphere: the one place the flight model and the renderer read air
/// state from, so both always see the same weather.
pub trait AtmosphereField {
    /// The air state at `position` at instant `utc`.
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError>;
}

/// The ICAO standard atmosphere with still air.
///
/// Ellipsoidal height is used as height above MSL: with no geoid model the
/// error equals the local geoid undulation (within about ±110 m worldwide).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StandardAtmosphere;

impl AtmosphereContent for StandardAtmosphere {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "icao-standard-atmosphere");
    }
}

impl AtmosphereField for StandardAtmosphere {
    fn sample(
        &self,
        position: &Geodetic,
        _utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let state = isa_at_geopotential(geometric_to_geopotential_m(position.height_m))?;
        Ok(AtmosphereSample {
            temperature_k: state.temperature_k,
            pressure_pa: state.pressure_pa,
            density_kg_m3: state.density_kg_m3,
            speed_of_sound_m_s: state.speed_of_sound_m_s,
            wind_ned_m_s: DVec3::ZERO,
            composition: GasComposition::earth_dry_air(),
            weather: WeatherState::CLEAR,
        })
    }
}

/// The ICAO standard atmosphere entered at mean sea level rather than the
/// ellipsoid, with an optional uniform wind.
///
/// Positions carry WGS84 ellipsoidal heights; the EGM96 geoid converts them to
/// orthometric heights first, so a field at `H = 0` reads exactly sea-level
/// ISA wherever the geoid lies.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GeoidStandardAtmosphere {
    wind_ned_m_s: DVec3,
}

impl GeoidStandardAtmosphere {
    /// Still air.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The same air moving at `wind_ned_m_s` (toward, north-east-down) at
    /// every point.
    #[must_use]
    pub fn with_wind(wind_ned_m_s: DVec3) -> Self {
        Self { wind_ned_m_s }
    }
}

impl AtmosphereContent for GeoidStandardAtmosphere {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "geoid-icao-standard-atmosphere");
        feed_f64s(f, &self.wind_ned_m_s.to_array());
    }
}

impl AtmosphereField for GeoidStandardAtmosphere {
    fn sample(
        &self,
        position: &Geodetic,
        _utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let msl_m = sim_geo::ellipsoidal_to_msl_egm96(position).0;
        let state = isa_at_geopotential(geometric_to_geopotential_m(msl_m))?;
        Ok(AtmosphereSample {
            temperature_k: state.temperature_k,
            pressure_pa: state.pressure_pa,
            density_kg_m3: state.density_kg_m3,
            speed_of_sound_m_s: state.speed_of_sound_m_s,
            wind_ned_m_s: self.wind_ned_m_s,
            composition: GasComposition::earth_dry_air(),
            weather: WeatherState::CLEAR,
        })
    }
}
