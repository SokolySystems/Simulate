//! Composite Earth atmosphere splicing a weather-capable lower atmosphere into
//! NRLMSISE-00 from sea level to the exosphere without pressure or density steps.

use std::sync::Arc;

use glam::DVec3;
use mbd_core::{AmbientGas, GasComposition};
use sim_geo::{Geodetic, UtcTime};

use crate::content::{AtmosphereContent, ContentAtmosphere, feed_f64s, feed_kind};
use crate::{
    AtmosphereError, AtmosphereField, AtmosphereSample, DEFAULT_SEA_LEVEL_PRESSURE_PA,
    DEFAULT_VISIBILITY_M, FullColumnAtmosphere, IcingRegime, Nrlmsise00Atmosphere,
    PrecipitationKind, RunwaySurfaceCondition, WeatherState,
};

#[cfg(test)]
mod tests;

const WEATHER_FADE_START_M: f64 = 32_000.0;
const WEATHER_FADE_END_M: f64 = 50_000.0;
const SPLICE_LOW_M: f64 = 75_000.0;
const SPLICE_HIGH_M: f64 = 95_000.0;

/// Full-column Earth atmosphere splicing a lower weather/wind model into
/// [`Nrlmsise00Atmosphere`] across `75..95 km` geometric altitude.
///
/// Below `75 km`, samples come from `lower` (falling back to [`FullColumnAtmosphere`]
/// if a limited-ceiling weather source returns [`AtmosphereError::OutOfRange`]),
/// with winds and weather faded smoothly between `32 km` and `50 km`.
#[derive(Clone)]
pub struct EarthCompositeAtmosphere {
    lower: Arc<dyn ContentAtmosphere>,
    upper: Nrlmsise00Atmosphere,
}

impl std::fmt::Debug for EarthCompositeAtmosphere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EarthCompositeAtmosphere")
            .field("upper", &self.upper)
            .finish_non_exhaustive()
    }
}

impl Default for EarthCompositeAtmosphere {
    fn default() -> Self {
        Self::standard()
    }
}

impl EarthCompositeAtmosphere {
    /// Builds a composite Earth atmosphere from `lower` and `upper`.
    #[must_use]
    pub fn new(lower: Arc<dyn ContentAtmosphere>, upper: Nrlmsise00Atmosphere) -> Self {
        Self { lower, upper }
    }

    /// Standard composite Earth column: [`FullColumnAtmosphere`] spliced into
    /// quiet [`Nrlmsise00Atmosphere`].
    #[must_use]
    pub fn standard() -> Self {
        Self {
            lower: Arc::new(FullColumnAtmosphere::new()),
            upper: Nrlmsise00Atmosphere::quiet(),
        }
    }

    fn sample_lower(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let raw = match self.lower.sample(position, utc) {
            Ok(sample) => sample,
            Err(AtmosphereError::OutOfRange { .. }) => {
                FullColumnAtmosphere::new().sample(position, utc)?
            }
            Err(err) => return Err(err),
        };
        Ok(attenuate_weather(raw, position.height_m))
    }
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn attenuate_weather(mut sample: AtmosphereSample, height_m: f64) -> AtmosphereSample {
    if height_m <= WEATHER_FADE_START_M {
        return sample;
    }
    if height_m >= WEATHER_FADE_END_M {
        sample.wind_ned_m_s = DVec3::ZERO;
        sample.weather = WeatherState::CLEAR;
        return sample;
    }
    let keep = 1.0 - smoothstep(WEATHER_FADE_START_M, WEATHER_FADE_END_M, height_m);
    sample.wind_ned_m_s *= keep;
    let w = &mut sample.weather;
    w.gust_ned_m_s *= keep;
    w.turbulence_edr *= keep;
    w.liquid_water_content_kg_m3 *= keep;
    w.ice_water_content_kg_m3 *= keep;
    w.precip_rate_mm_h *= keep;
    w.relative_humidity *= keep;
    w.aerosol_optical_depth *= keep;
    w.dust_optical_depth *= keep;
    w.icing_severity *= keep;
    w.lightning_flash_rate_per_min *= keep;
    w.cape_j_kg *= keep;
    w.surface_wind_20ft_m_s *= keep;
    w.sea_level_pressure_pa = DEFAULT_SEA_LEVEL_PRESSURE_PA
        + (w.sea_level_pressure_pa - DEFAULT_SEA_LEVEL_PRESSURE_PA) * keep;
    w.visibility_m = DEFAULT_VISIBILITY_M + (w.visibility_m - DEFAULT_VISIBILITY_M) * keep;
    if keep < 0.05 {
        w.precip_kind = PrecipitationKind::None;
        w.icing_regime = IcingRegime::None;
        w.runway_condition = RunwaySurfaceCondition::Dry;
    }
    sample
}

fn log_blend(a: f64, b: f64, w: f64) -> f64 {
    if a > 0.0 && b > 0.0 {
        (a.ln() * (1.0 - w) + b.ln() * w).exp()
    } else {
        a + (b - a) * w
    }
}

fn blend_samples(lower: AtmosphereSample, upper: AtmosphereSample, w: f64) -> AtmosphereSample {
    let temperature_k = lower.temperature_k + (upper.temperature_k - lower.temperature_k) * w;
    let pressure_pa = log_blend(lower.pressure_pa, upper.pressure_pa, w);
    let density_kg_m3 = log_blend(lower.density_kg_m3, upper.density_kg_m3, w);
    let composition = if w < 0.5 {
        lower.composition
    } else {
        upper.composition
    };
    let speed_of_sound_m_s =
        AmbientGas::from_state_and_composition(pressure_pa, temperature_k, composition).map_or(
            lower.speed_of_sound_m_s + (upper.speed_of_sound_m_s - lower.speed_of_sound_m_s) * w,
            |g| g.sound_speed_m_s,
        );
    let _unused_fallback: GasComposition = composition;
    AtmosphereSample {
        temperature_k,
        pressure_pa,
        density_kg_m3,
        speed_of_sound_m_s,
        wind_ned_m_s: lower.wind_ned_m_s * (1.0 - w),
        composition,
        weather: WeatherState::CLEAR,
    }
}

impl AtmosphereField for EarthCompositeAtmosphere {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let h = position.height_m;
        if h <= SPLICE_LOW_M {
            return self.sample_lower(position, utc);
        }
        if h >= SPLICE_HIGH_M {
            return self.upper.sample(position, utc);
        }
        let lower = self.sample_lower(position, utc)?;
        let upper = self.upper.sample(position, utc)?;
        let w = smoothstep(SPLICE_LOW_M, SPLICE_HIGH_M, h);
        Ok(blend_samples(lower, upper, w))
    }
}

impl AtmosphereContent for EarthCompositeAtmosphere {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "earth-composite-atmosphere");
        feed_f64s(
            f,
            &[
                WEATHER_FADE_START_M,
                WEATHER_FADE_END_M,
                SPLICE_LOW_M,
                SPLICE_HIGH_M,
            ],
        );
        self.lower.visit_content(f);
        self.upper.visit_content(f);
    }
}
