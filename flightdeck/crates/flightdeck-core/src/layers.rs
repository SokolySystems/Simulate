//! Canonical Rust layer configuration synchronizing EFB Map, SVS, Airspace, Airmass Weather,
//! Traffic tiering, and Briefing hazard visibility across Apple and future non-Apple hosts.

use flightdeck_link::TrafficFilterMode;
use flightdeck_map::navdata::MapStyleOverrides;
use serde::{Deserialize, Serialize};

/// Canonical EFB layer state shared between Rust (`FlightDeckSession`), MapLibre styling, and SwiftUI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerConfiguration {
    /// Chart overlay identifier (`"none"`, `"vfr"`, `"ifrLow"`, `"ifrHigh"`).
    pub chart_overlay: String,
    /// Base surface identifier (`"vectorDark"`, `"vectorLight"`, `"terrain"`, `"satellite"`).
    pub base_surface: String,
    /// Aeronautical vector navdata points & airways enabled.
    pub aeronautical_enabled: bool,
    /// Surveyed runway polygons, taxiways, and centerlines enabled.
    pub airport_surface_enabled: bool,
    /// Active flight-plan legs and waypoint labels enabled.
    pub flight_plan_route_enabled: bool,
    /// Multi-source ADS-B / TIS-B / MLAT traffic overlay enabled.
    pub traffic_enabled: bool,
    /// Traffic clutter policy wire code (`0` = Smart, `1` = VerticalBand, `2` = All).
    pub traffic_filter_mode: u8,
    /// Community/relay Internet ADS-B polling enabled.
    pub internet_traffic_enabled: bool,
    /// NEXRAD radar layer toggle (`Airmass` weather pipeline).
    pub weather_radar_enabled: bool,
    /// METAR / TAF flight category rings toggle (`Airmass` weather pipeline).
    pub weather_metar_enabled: bool,
    /// AIRMET / SIGMET hazard polygons toggle (`Airmass` weather pipeline).
    pub weather_advisories_enabled: bool,
    /// 3D / 2D NASR airspace shelves enabled.
    pub airspace_enabled: bool,
    /// Airspace vertical ceiling cap enabled (`P/R/W/TFR` remain always visible).
    pub airspace_altitude_cap_enabled: bool,
    /// Airspace ceiling cap height above ownship MSL in feet (default `3,000 ft`).
    pub airspace_altitude_cap_above_ft: i32,
    /// Briefing NOTAMs & TFR hazard visibility (single source of truth).
    pub notices_tfr_visible: bool,
    /// FAA Digital Obstacle File towers/turbines toggle (`Planned`).
    pub dof_obstacles_enabled: bool,
    /// Terrain-aware best-glide ring toggle (`Planned`).
    pub glide_advisor_enabled: bool,
    /// Georeferenced approach / airport plate overlay enabled.
    pub plate_overlay_enabled: bool,
    /// Map symbology style preset (`"auto"`, `"vfr"`, `"ifr"`, `"briefing"`).
    pub style_preset: String,
    /// Bounded user overrides applied atop the active map symbology preset.
    pub style_overrides: MapStyleOverrides,
}

impl Default for LayerConfiguration {
    fn default() -> Self {
        Self {
            chart_overlay: "vfr".to_owned(),
            base_surface: "vectorDark".to_owned(),
            aeronautical_enabled: true,
            airport_surface_enabled: true,
            flight_plan_route_enabled: true,
            traffic_enabled: true,
            traffic_filter_mode: 0,
            internet_traffic_enabled: true,
            weather_radar_enabled: false,
            weather_metar_enabled: false,
            weather_advisories_enabled: false,
            airspace_enabled: true,
            airspace_altitude_cap_enabled: false,
            airspace_altitude_cap_above_ft: 3_000,
            notices_tfr_visible: true,
            dof_obstacles_enabled: false,
            glide_advisor_enabled: false,
            plate_overlay_enabled: false,
            style_preset: "auto".to_owned(),
            style_overrides: MapStyleOverrides::default(),
        }
    }
}

impl LayerConfiguration {
    /// Converts `traffic_filter_mode` wire byte into [`TrafficFilterMode`].
    #[must_use]
    pub const fn to_traffic_filter_mode(&self) -> TrafficFilterMode {
        TrafficFilterMode::from_code(self.traffic_filter_mode)
    }

    /// Serializes configuration to compact JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Parses configuration from JSON, falling back safely for omitted fields.
    ///
    /// # Errors
    ///
    /// Returns [`serde_json::Error`] if input is malformed JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_json_roundtrip_preserve_invariants() {
        let def = LayerConfiguration::default();
        assert!(def.airport_surface_enabled);
        assert!(def.flight_plan_route_enabled);
        assert_eq!(def.to_traffic_filter_mode(), TrafficFilterMode::Smart);
        assert!(def.notices_tfr_visible);

        let partial = r#"{"chart_overlay":"ifrLow","traffic_filter_mode":1,"airspace_altitude_cap_enabled":true}"#;
        let parsed = LayerConfiguration::from_json(partial).ok();
        assert!(parsed.is_some());
        if let Some(cfg) = parsed {
            assert_eq!(cfg.chart_overlay, "ifrLow");
            assert_eq!(cfg.to_traffic_filter_mode(), TrafficFilterMode::VerticalBand);
            assert!(cfg.airspace_altitude_cap_enabled);
            assert_eq!(cfg.airspace_altitude_cap_above_ft, 3_000);
            assert!(cfg.airport_surface_enabled);
        }
    }
}
