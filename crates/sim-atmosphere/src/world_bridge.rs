//! Bridges `world` (`world-atmosphere` and `world-aloft`) into
//! [`AtmosphereField`] and [`CloudField`].

use glam::DVec3;
use mbd_core::GasComposition;
use sim_geo::{Geodetic, UtcTime};
use world_aloft::{AloftModel, CloudGenus, WindModel, dry_air_speed_of_sound_m_s};
use world_atmosphere::{
    Altitude, AtmosphereError as WorldAtmosphereError, AtmosphereModel, AtmospherePoint, Isa,
};
use world_core::DecimalYear;

use crate::content::{AtmosphereContent, feed_kind};
use crate::{
    AtmosphereError, AtmosphereField, AtmosphereSample, CloudField, CloudKind, CloudSample,
    WeatherState,
};

#[cfg(test)]
mod tests;

/// Converts [`UtcTime`] (`f64` Unix seconds) into [`DecimalYear`] with sub-second
/// linear interpolation across the enclosing whole-second boundary.
pub fn utc_to_decimal_year(utc: UtcTime) -> DecimalYear {
    utc.to_decimal_year()
}

fn to_atmosphere_point(position: &Geodetic, utc: UtcTime) -> AtmospherePoint {
    AtmospherePoint {
        latitude_deg: position.lat_deg(),
        longitude_deg: position.lon_deg(),
        altitude: Altitude::GeometricMsl(position.height_m),
        at: utc.to_decimal_year(),
    }
}

fn map_world_error(err: WorldAtmosphereError) -> AtmosphereError {
    match err {
        WorldAtmosphereError::OutsideDomain {
            geopotential_m,
            lowest_m,
            highest_m,
        } => AtmosphereError::OutOfRange {
            geopotential_m,
            floor_m: lowest_m,
            ceiling_m: highest_m,
        },
    }
}

/// Adapts any [`world_atmosphere::AtmosphereModel`] into an [`AtmosphereField`]
/// with still air (`wind_ned_m_s = 0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldAtmosphere<M>(pub M);

impl<M: AtmosphereModel> AtmosphereField for WorldAtmosphere<M> {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let state = self
            .0
            .state(to_atmosphere_point(position, utc))
            .map_err(map_world_error)?;
        Ok(AtmosphereSample {
            temperature_k: state.temperature_k,
            pressure_pa: state.pressure_pa,
            density_kg_m3: state.density_kg_m3,
            speed_of_sound_m_s: dry_air_speed_of_sound_m_s(state.temperature_k),
            wind_ned_m_s: DVec3::ZERO,
            composition: GasComposition::earth_dry_air(),
            weather: WeatherState::CLEAR,
        })
    }
}

impl AtmosphereField for Isa {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        WorldAtmosphere(*self).sample(position, utc)
    }
}

impl AtmosphereContent for AloftModel {
    fn visit_content(&self, f: &mut dyn FnMut(&[u8])) {
        feed_kind(f, "world-aloft-model");
        f(&self.revision().to_le_bytes());
    }
}

impl AtmosphereField for AloftModel {
    fn sample(
        &self,
        position: &Geodetic,
        utc: UtcTime,
    ) -> Result<AtmosphereSample, AtmosphereError> {
        let sample =
            WindModel::sample(self, to_atmosphere_point(position, utc)).map_err(map_world_error)?;
        let wind_ned_m_s = DVec3::new(
            sample.wind_ned_m_s.north_m,
            sample.wind_ned_m_s.east_m,
            sample.wind_ned_m_s.down_m,
        );
        // AloftModel reports scalar gust speed; orient along the horizontal wind
        // vector when present, or due north when horizontal mean wind is zero.
        let horiz = DVec3::new(wind_ned_m_s.x, wind_ned_m_s.y, 0.0);
        let gust_dir = if horiz.length_squared() > 1.0e-12 {
            horiz.normalize()
        } else {
            DVec3::X
        };
        let weather = WeatherState {
            gust_ned_m_s: gust_dir * sample.gust_m_s.max(0.0),
            turbulence_edr: sample.turbulence_edr.max(0.0),
            ..WeatherState::CLEAR
        };
        Ok(AtmosphereSample {
            temperature_k: sample.state.temperature_k,
            pressure_pa: sample.state.pressure_pa,
            density_kg_m3: sample.state.density_kg_m3,
            speed_of_sound_m_s: sample.speed_of_sound_m_s,
            wind_ned_m_s,
            composition: GasComposition::earth_dry_air(),
            weather,
        })
    }
}

impl CloudField for AloftModel {
    fn sample(&self, position: &Geodetic, utc: UtcTime) -> Option<CloudSample> {
        let layer = self.cloud_at((*position).into(), utc.to_decimal_year())?;
        let kind = match layer.genus {
            CloudGenus::Stratiform => CloudKind::Stratiform,
            CloudGenus::Cumuliform => CloudKind::Cumuliform,
            CloudGenus::Convective => CloudKind::Convective,
            CloudGenus::Cirriform => CloudKind::Cirriform,
            _ => CloudKind::Stratiform,
        };
        Some(CloudSample {
            coverage: layer.coverage.clamp(0.0, 1.0) as f32,
            base_m: layer.base_msl_m as f32,
            top_m: layer.top_msl_m as f32,
            kind,
        })
    }
}
