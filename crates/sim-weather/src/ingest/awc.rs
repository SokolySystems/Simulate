//! AWC Data API (`https://aviationweather.gov/api/data/`) schemas and parsers
//! shared with [`airmass_awc`], plus `sim-geo` station selection helpers.

mod observations;
mod parse;

pub use airmass_awc::{
    AwcAirmet, AwcCloudLayer, AwcHazardType, AwcMetar, AwcPirep, AwcSigmet, AwcTaf,
    AwcTafForecast, AwcWindTemp, AwcWindTempLevel, parse_visib_m,
};
pub use observations::AwcMetarSimExt;
pub use parse::{decode_wx_string, parse_fd_wind_group, parse_raw_metar};
