//! 4D real-time and controllable atmospheric weather engine for `Simulate`.
//!
//! [`WeatherWorld`] implements [`sim_atmosphere::AtmosphereField`],
//! [`sim_atmosphere::CloudField`], and [`sim_atmosphere::AtmosphereContent`]
//! with Meteoblue-class 60-layer NWP cubes, AWC METAR/TAF/PIREP/SIGMET/WindTemp
//! and FAA NOTAM GeoJSON / NEXRAD mosaic gateway contracts, convective storms,
//! thermals, dead reckoning, and multi-planet thermodynamic abstractions.

mod assimilation;
mod briefing;
mod dead_reckoning;
mod error;
mod ingest;
mod planet;
mod presets;
mod storms;
mod synoptic;
mod thermals;
mod thermo;
mod world;

#[cfg(test)]
mod tests;

pub use briefing::{synthesize_atis, synthesize_metar};
pub use dead_reckoning::{
    DeadReckoningLeg, DeadReckoningWaypoint, WindTriangleSolution, plan_dead_reckoning_route,
    solve_wind_triangle,
};
pub use error::WeatherError;
pub use ingest::{
    AwcAirmet, AwcCloudLayer, AwcHazardType, AwcMetar, AwcMetarSimExt, AwcPirep, AwcSigmet, AwcTaf,
    AwcTafForecast, AwcWindTemp, AwcWindTempLevel, DEFAULT_NWP_LAYERS, NotamFeature,
    NotamFeatureCollection, NotamGeometry, NotamProperties, NotamRecord, NwpColumn, NwpDomain,
    NwpGridCube, NwpLayerSample, NwpSurfaceCell, RadarMosaicGrid, StormCellReport,
    WeatherFeedBundle, parse_fd_wind_group, parse_raw_metar, parse_runway_condition_from_notam,
    synthetic_mid_atlantic_gateway_bundle,
};
pub use planet::{PlanetaryAtmosphereSpec, VaporPressureModel};
pub use presets::{CustomWeatherParams, WeatherPreset, surface_wind_ned};
pub use storms::{
    ConvectiveCell, DustStorm, Microburst, SquallLine, StormDelta, StormLifecycle, TropicalCyclone,
    WeatherPhenomenon,
};
pub use synoptic::{SynopticConfig, SynopticSample};
pub use thermals::{ThermalConfig, sample_orographic_wave, sample_thermal_draft};
pub use thermo::{
    classify_icing, dewpoint_from_t_rh, lifting_condensation_level_m, moist_air_density_kg_m3,
    moist_speed_of_sound_m_s, precip_rate_from_dbz, radar_dbz_from_precip,
    relative_humidity_from_t_td, saturation_vapor_pressure_ice_pa,
    saturation_vapor_pressure_water_pa, visibility_from_hydrometeors_m, wet_bulb_temp_k,
};
pub use world::{UniformWeatherOverrides, WeatherWorld};
