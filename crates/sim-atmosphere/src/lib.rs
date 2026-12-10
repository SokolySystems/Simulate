//! Atmosphere and cloud fields: what the flight model and the renderer sample
//! at a position and UTC instant.
//!
//! [`AtmosphereField`] is the seam real weather (GRIB-driven 4D fields) plugs
//! into; [`StandardAtmosphere`] is the ICAO standard atmosphere with no wind,
//! [`GeoidStandardAtmosphere`] enters it at EGM96 mean sea level,
//! [`ReentryAtmosphere`] extends it continuously from sea level to space, and
//! [`VacuumAtmosphere`] serves airless bodies and deep space.
//! [`FullColumnAtmosphere`] carries the whole column over the EGM96 geoid with
//! wind, and [`FlowRegime`] classifies rarefied flow by Knudsen number.
//! [`CloudField`] is the weather-map input a volumetric cloud raymarcher reads.

mod cloud;
mod composite;
mod content;
mod field;
mod full_column;
mod isa;
mod mars;
mod nrlmsise00;
mod planetary;
mod preset;
mod rarefied;
mod reentry;
mod regional;
mod thermosphere;
mod vacuum;
mod weather;
mod world_bridge;

pub use cloud::{ClearSky, CloudField, CloudKind, CloudLayerSample, CloudSample};
pub use composite::EarthCompositeAtmosphere;
pub use content::{AtmosphereContent, ContentAtmosphere, feed_f64s, feed_kind, feed_u64};
pub use field::{
    AtmosphereError, AtmosphereField, AtmosphereSample, GeoidStandardAtmosphere, StandardAtmosphere,
};
pub use full_column::FullColumnAtmosphere;
pub use isa::{IsaState, geometric_to_geopotential_m, isa_at_geopotential};
pub use mars::{
    MARS_GAMMA, MARS_GAS_CONSTANT_J_KG_K, MarsAtmosphere, MarsClimate, MarsDustScenario,
    mars_geometric_to_geopotential_m,
};
pub use mbd_core::{AmbientGas, GasComposition, GasSpecies};
pub use nrlmsise00::{Nrlmsise00Activity, Nrlmsise00Atmosphere};
pub use planetary::{TitanAtmosphere, VenusAtmosphere};
pub use preset::{WeatherConditions, WeatherPreset, WindPreset};
pub use rarefied::FlowRegime;
pub use reentry::ReentryAtmosphere;
pub use regional::{
    RegionalWeatherBounds, RegionalWeatherCell, RegionalWeatherGrid, precip_rate_to_intensity,
    precip_rate_to_visibility_m, reflectivity_dbz_to_precip_rate_mm_h,
};
pub use thermosphere::VleoThermosphereAtmosphere;
pub use vacuum::{COSMIC_BACKGROUND_K, VacuumAtmosphere};
pub use weather::{
    CLEAR_RADAR_DBZ, DEFAULT_SEA_LEVEL_PRESSURE_PA, DEFAULT_VISIBILITY_M, IcingRegime,
    PrecipitationKind, RunwaySurfaceCondition, WeatherState,
};
pub use world_bridge::{WorldAtmosphere, utc_to_decimal_year};
pub use world_thermosphere::{
    ApHistory, Effect, GeomagneticActivity, NumberDensities, Switch, Switches, ThermosphereState,
    space_weather::{
        CalendarDate, IndexQuality, SpaceWeatherDay, SpaceWeatherError, SpaceWeatherSource,
        SpaceWeatherTable,
    },
};
