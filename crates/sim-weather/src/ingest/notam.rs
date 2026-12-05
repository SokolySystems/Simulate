//! FAA FNS NOTAM GeoJSON & ICAO SNOWTAM/FICON runway contamination contracts.

use serde::{Deserialize, Serialize};
use sim_atmosphere::RunwaySurfaceCondition;

/// GeoJSON FeatureCollection mirroring FAA FNS / ICAO NOTAM responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotamFeatureCollection {
    /// GeoJSON type (`"FeatureCollection"`).
    #[serde(rename = "type")]
    pub collection_type: String,
    /// NOTAM features in this response.
    pub features: Vec<NotamFeature>,
}

/// One GeoJSON NOTAM feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotamFeature {
    /// GeoJSON type (`"Feature"`).
    #[serde(rename = "type")]
    pub feature_type: String,
    /// Spatial footprint of the notice.
    pub geometry: Option<NotamGeometry>,
    /// Structured NOTAM properties.
    pub properties: NotamProperties,
}

/// Spatial geometry attached to a NOTAM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum NotamGeometry {
    /// Point `[lon_deg, lat_deg]`.
    Point {
        /// Longitude, latitude in degrees.
        coordinates: [f64; 2],
    },
    /// Closed outer ring `[[lon_deg, lat_deg], ...]`.
    Polygon {
        /// Rings of `[lon_deg, lat_deg]`.
        coordinates: Vec<Vec<[f64; 2]>>,
    },
    /// Circular area centered at `(lat_deg, lon_deg)`.
    Circle {
        /// Center `(lat_deg, lon_deg)`.
        center_lat_lon: [f64; 2],
        /// Radius, metres.
        radius_m: f64,
    },
}

/// FAA NOTAM GeoJSON properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotamProperties {
    /// Unique NOTAM identifier (e.g. `"!DOV 12/004"`).
    #[serde(rename = "notamId")]
    pub notam_id: String,
    /// Affected ICAO location / aerodrome (`"KDOV"`, `"KZDC"`).
    #[serde(default)]
    pub location: String,
    /// Controlling FIR or ICAO account.
    #[serde(rename = "affectedFIR", default)]
    pub affected_fir: String,
    /// Effective start timestamp, Unix seconds.
    #[serde(rename = "startTime", default)]
    pub start_time: i64,
    /// Expiration timestamp, Unix seconds (`None` for permanent).
    #[serde(rename = "endTime", default)]
    pub end_time: Option<i64>,
    /// Classification (`DOM`, `INTL`, `FDC`, `TFR`, `RWY`, `FICON`).
    #[serde(default)]
    pub classification: String,
    /// Lower altitude bound, feet MSL.
    #[serde(default)]
    pub floor_ft: Option<i32>,
    /// Upper altitude bound, feet MSL.
    #[serde(default)]
    pub ceiling_ft: Option<i32>,
    /// Raw NOTAM body text.
    #[serde(default)]
    pub text: String,
}

/// Normalized in-sim NOTAM record used for weather/runway contamination & briefing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotamRecord {
    /// Unique identifier.
    pub notam_id: String,
    /// ICAO station or FIR.
    pub location: String,
    /// Anchor latitude, degrees.
    pub lat: f64,
    /// Anchor longitude, degrees.
    pub lon: f64,
    /// Horizontal applicability radius, metres.
    pub radius_m: f64,
    /// Effective start, Unix seconds.
    pub start_time: i64,
    /// Effective end, Unix seconds.
    pub end_time: Option<i64>,
    /// Lower altitude, feet MSL.
    pub floor_ft: i32,
    /// Upper altitude, feet MSL.
    pub ceiling_ft: i32,
    /// Classification (`TFR`, `FICON`, `CONVECTIVE`, `TURB`, `ICE`, `RWY`).
    pub classification: String,
    /// Raw text.
    pub text: String,
}

impl NotamRecord {
    /// Extracts a normalized record from a GeoJSON [`NotamFeature`].
    #[must_use]
    pub fn from_feature(feature: &NotamFeature) -> Self {
        let (lat, lon, radius_m) = match &feature.geometry {
            Some(NotamGeometry::Point { coordinates }) => (coordinates[1], coordinates[0], 9_260.0),
            Some(NotamGeometry::Circle {
                center_lat_lon,
                radius_m,
            }) => (center_lat_lon[0], center_lat_lon[1], *radius_m),
            Some(NotamGeometry::Polygon { coordinates }) => polygon_centroid(coordinates),
            None => (0.0, 0.0, 9_260.0),
        };
        Self {
            notam_id: feature.properties.notam_id.clone(),
            location: feature.properties.location.clone(),
            lat,
            lon,
            radius_m,
            start_time: feature.properties.start_time,
            end_time: feature.properties.end_time,
            floor_ft: feature.properties.floor_ft.unwrap_or(0),
            ceiling_ft: feature.properties.ceiling_ft.unwrap_or(60_000),
            classification: feature.properties.classification.clone(),
            text: feature.properties.text.clone(),
        }
    }
}

fn polygon_centroid(rings: &[Vec<[f64; 2]>]) -> (f64, f64, f64) {
    let Some(ring) = rings.first().filter(|r| !r.is_empty()) else {
        return (0.0, 0.0, 9_260.0);
    };
    let count = ring.len() as f64;
    let mut sum_lat = 0.0;
    let mut sum_lon = 0.0;
    for &[lon, lat] in ring {
        sum_lat += lat;
        sum_lon += lon;
    }
    let c_lat = sum_lat / count;
    let c_lon = sum_lon / count;
    let mut max_r_m = 5_000.0_f64;
    let cos_lat = libm::cos(c_lat.to_radians()).abs().max(0.1);
    for &[lon, lat] in ring {
        let dn = (lat - c_lat) * 111_320.0;
        let de = (lon - c_lon) * 111_320.0 * cos_lat;
        max_r_m = max_r_m.max(libm::hypot(dn, de));
    }
    (c_lat, c_lon, max_r_m)
}

/// Parses ICAO FICON / SNOWTAM runway condition codes (e.g. `RWY 01 FICON 3/3/3 WET SNOW`
/// or `RCR 2/2/2 SLUSH`) into [`RunwaySurfaceCondition`].
#[must_use]
pub fn parse_runway_condition_from_notam(text: &str) -> Option<RunwaySurfaceCondition> {
    let u = text.to_ascii_uppercase();
    if !u.contains("FICON") && !u.contains("RCR") && !u.contains("RWYCC") && !u.contains("SNOWTAM")
    {
        return None;
    }
    if u.contains("WET ICE") || u.contains("0/0/0") {
        return Some(RunwaySurfaceCondition::WetIce);
    }
    if u.contains("ICE") || u.contains("1/1/1") {
        return Some(RunwaySurfaceCondition::Ice);
    }
    if u.contains("SLUSH") {
        return Some(RunwaySurfaceCondition::Slush);
    }
    if u.contains("STANDING WATER") || u.contains("2/2/2") {
        return Some(RunwaySurfaceCondition::StandingWater);
    }
    if u.contains("WET SNOW") {
        return Some(RunwaySurfaceCondition::WetSnow);
    }
    if u.contains("COMPACTED SNOW") || u.contains("3/3/3") {
        return Some(RunwaySurfaceCondition::CompactedSnow);
    }
    if u.contains("DRY SNOW") || u.contains("4/4/4") {
        return Some(RunwaySurfaceCondition::DrySnow);
    }
    if u.contains("WET") || u.contains("5/5/5") {
        return Some(RunwaySurfaceCondition::Wet);
    }
    if u.contains("DAMP") {
        return Some(RunwaySurfaceCondition::Damp);
    }
    if u.contains("DRY") || u.contains("6/6/6") {
        return Some(RunwaySurfaceCondition::Dry);
    }
    None
}
