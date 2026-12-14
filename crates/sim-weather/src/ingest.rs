//! External aviation weather & airspace ingestion contracts ready for an
//! offline/server gateway: AWC (`https://aviationweather.gov/data/api/`), FAA
//! FNS NOTAM GeoJSON, NEXRAD/MRMS radar mosaics, and Meteoblue-class 60-layer
//! NWP atmospheric cubes.

pub mod awc;
pub mod gateway;
pub mod nexrad;
pub mod notam;
pub mod nwp;

pub use awc::{
    AwcAirmet, AwcCloudLayer, AwcHazardType, AwcMetar, AwcMetarSimExt, AwcPirep, AwcSigmet, AwcTaf,
    AwcTafForecast, AwcWindTemp, AwcWindTempLevel, parse_fd_wind_group, parse_raw_metar,
};
pub use gateway::{WeatherFeedBundle, synthetic_mid_atlantic_gateway_bundle};
pub use nexrad::{RadarMosaicGrid, StormCellReport};
pub use notam::{
    NotamFeature, NotamFeatureCollection, NotamGeometry, NotamProperties, NotamRecord,
    parse_runway_condition_from_notam,
};
pub use nwp::{
    DEFAULT_NWP_LAYERS, NwpColumn, NwpDomain, NwpGridCube, NwpLayerSample, NwpSurfaceCell,
};
