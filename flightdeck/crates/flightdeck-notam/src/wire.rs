//! Wire schemas and zero-dependency RFC-3339 parser matching `sokoly-cloud` `nms-relay`.

mod rfc3339;

use great_circle::{LatLon, Sphere};
pub use rfc3339::{format_unix_rfc3339, parse_rfc3339_unix_s};
use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// Geographic coordinate emitted by `nms-relay` JSON payloads.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NmsLatLon {
    /// Latitude in WGS-84 degrees.
    pub lat: f64,
    /// Longitude in WGS-84 degrees.
    pub lon: f64,
}

impl NmsLatLon {
    /// Where that is.
    #[must_use]
    pub const fn position(self) -> LatLon {
        LatLon::new(self.lat, self.lon)
    }
}

/// GeoJSON-compatible geometry emitted by `nms-relay` (including `circle_m` foreign member).
#[derive(Clone, Debug, PartialEq)]
pub enum NmsGeometry {
    /// Point location.
    Point {
        /// `[lon, lat]`.
        coordinates: [f64; 2],
    },
    /// Geodesic circle represented on wire as `Point` + `circle_m`.
    Circle {
        /// Center `[lon, lat]`.
        coordinates: [f64; 2],
        /// Radius in metres.
        circle_m: f64,
    },
    /// Single outer polygon ring in `[lon, lat]` pairs.
    Polygon {
        /// Outer linear ring wrapped in Polygon coordinate list `[ring]`.
        coordinates: Vec<Vec<[f64; 2]>>,
    },
    /// Multiple polygon outer rings in `[lon, lat]` pairs.
    MultiPolygon {
        /// Array of polygon coordinate lists `[[ring], ...]`.
        coordinates: Vec<Vec<Vec<[f64; 2]>>>,
    },
}

impl NmsGeometry {
    /// Representative centroid `(lat_deg, lon_deg)`.
    #[must_use]
    pub fn representative_lat_lon(&self) -> Option<(f64, f64)> {
        match self {
            Self::Point {
                coordinates: [lon, lat],
            }
            | Self::Circle {
                coordinates: [lon, lat],
                ..
            } => Some((*lat, *lon)),
            Self::Polygon { coordinates } => ring_centroid(coordinates.first()?.as_slice()),
            Self::MultiPolygon { coordinates } => {
                ring_centroid(coordinates.first()?.first()?.as_slice())
            }
        }
    }

    /// Returns closed `[lon, lat]` outer rings when this geometry represents an area or circle.
    #[must_use]
    pub fn polygon_rings_lon_lat(&self, circle_segments: usize) -> Vec<Vec<[f64; 2]>> {
        match self {
            Self::Point { .. } => Vec::new(),
            Self::Circle {
                coordinates: [lon, lat],
                circle_m,
            } => vec![Sphere::EARTH.circle(
                LatLon::new(*lat, *lon),
                *circle_m,
                circle_segments.max(12),
            )],
            Self::Polygon { coordinates } => coordinates
                .first()
                .map(|r| vec![ensure_closed_ring(r)])
                .unwrap_or_default(),
            Self::MultiPolygon { coordinates } => coordinates
                .iter()
                .filter_map(|p| p.first().map(|r| ensure_closed_ring(r)))
                .collect(),
        }
    }
}

impl Serialize for NmsGeometry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        match self {
            Self::Point { coordinates } => {
                map.serialize_entry("type", "Point")?;
                map.serialize_entry("coordinates", coordinates)?;
            }
            Self::Circle {
                coordinates,
                circle_m,
            } => {
                map.serialize_entry("type", "Point")?;
                map.serialize_entry("coordinates", coordinates)?;
                map.serialize_entry("circle_m", circle_m)?;
            }
            Self::Polygon { coordinates } => {
                map.serialize_entry("type", "Polygon")?;
                map.serialize_entry("coordinates", coordinates)?;
            }
            Self::MultiPolygon { coordinates } => {
                map.serialize_entry("type", "MultiPolygon")?;
                map.serialize_entry("coordinates", coordinates)?;
            }
        }
        map.end()
    }
}

#[derive(Deserialize)]
struct GeometryRepr {
    #[serde(rename = "type")]
    kind: String,
    coordinates: Value,
    #[serde(default)]
    circle_m: Option<f64>,
}

impl<'de> Deserialize<'de> for NmsGeometry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = GeometryRepr::deserialize(deserializer)?;
        let bad = |e: serde_json::Error| D::Error::custom(format!("geometry coordinates: {e}"));
        match repr.kind.as_str() {
            "Point" | "Circle" => {
                let coords: [f64; 2] = serde_json::from_value(repr.coordinates).map_err(bad)?;
                Ok(match repr.circle_m {
                    Some(radius_m) => Self::Circle {
                        coordinates: coords,
                        circle_m: radius_m,
                    },
                    None => Self::Point {
                        coordinates: coords,
                    },
                })
            }
            "Polygon" => {
                let coords: Vec<Vec<[f64; 2]>> =
                    serde_json::from_value(repr.coordinates).map_err(bad)?;
                Ok(Self::Polygon {
                    coordinates: coords,
                })
            }
            "MultiPolygon" => {
                let coords: Vec<Vec<Vec<[f64; 2]>>> =
                    serde_json::from_value(repr.coordinates).map_err(bad)?;
                Ok(Self::MultiPolygon {
                    coordinates: coords,
                })
            }
            other => Err(D::Error::custom(format!(
                "unsupported geometry type `{other}`"
            ))),
        }
    }
}

fn ensure_closed_ring(ring: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = ring.to_vec();
    if let (Some(first), Some(last)) = (out.first().copied(), out.last().copied())
        && first != last
    {
        out.push(first);
    }
    out
}

fn ring_centroid(ring: &[[f64; 2]]) -> Option<(f64, f64)> {
    let pts = if ring.len() > 1 && ring.first() == ring.last() {
        ring.get(..ring.len().saturating_sub(1)).unwrap_or(ring)
    } else {
        ring
    };
    if pts.is_empty() {
        return None;
    }
    let mut lat_sum = 0.0;
    let mut lon_sum = 0.0;
    for &[lon, lat] in pts {
        lat_sum += lat;
        lon_sum += lon;
    }
    let denom = pts.len() as f64;
    Some((lat_sum / denom, lon_sum / denom))
}

/// NMS issuing classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NmsClassification {
    /// US domestic.
    #[serde(rename = "DOM")]
    Domestic,
    /// ICAO international series.
    #[serde(rename = "INTL")]
    International,
    /// Flight Data Center.
    #[serde(rename = "FDC")]
    Fdc,
    /// Military.
    #[serde(rename = "MIL")]
    Military,
    /// Local military.
    #[serde(rename = "LMIL")]
    LocalMilitary,
    /// Unrecognized classification preserved safely.
    #[serde(other)]
    Other,
}

/// NMS subject keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum NmsKeyword {
    /// Runway.
    Rwy,
    /// Taxiway.
    Twy,
    /// Aerodrome.
    Ad,
    /// Navaid.
    Nav,
    /// Communications.
    Com,
    /// Airspace.
    Airspace,
    /// Obstacle.
    Obst,
    /// Instrument procedure.
    Iap,
    /// Temporary flight restriction.
    Tfr,
    /// Special use airspace activation.
    Sua,
    /// Anything else.
    #[serde(other)]
    Other,
}

/// NMS severity tier ordered least to most critical.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NmsSeverity {
    /// Background info.
    #[default]
    Info,
    /// Advisory.
    Advisory,
    /// Caution.
    Caution,
    /// Warning / closure / TFR.
    Warning,
}

/// Vertical reference datum emitted by `nms-relay`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NmsAltitudeDatum {
    /// Surface.
    Sfc,
    /// Above ground level.
    Agl,
    /// Above mean sea level.
    Msl,
    /// Flight level.
    Fl,
    /// Unlimited.
    Unl,
    /// Fallback datum.
    #[serde(other)]
    Unknown,
}

/// One normalized NOTAM payload from `nms-relay` or compatible regional relay feeds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NmsNotamItem {
    /// Source record identifier (`NMS_ID_...`).
    #[serde(default)]
    pub nms_id: String,
    /// Display identifier (`!EWR 12/045`, `FDC 6/3491`, `A5543/26 KBDL`).
    pub notam_id: String,
    /// Canonical cross-source primary key emitted by server (`fdc:...`, `dom:...`, `icao:...`).
    #[serde(default)]
    pub canonical_key: String,
    /// Contributing sources (`["faa_nms"]`, `["faa_graphic_tfr", "faa_nms"]`, ...).
    #[serde(default)]
    pub sources: Vec<String>,
    /// Issuing office (`EWR`, `FDC`, `KZBW`).
    #[serde(default)]
    pub accountability: String,
    /// Affected facility (`EWR`, `KEWR`).
    #[serde(default)]
    pub location: String,
    /// Optional ICAO location indicator.
    #[serde(default)]
    pub icao_location: Option<String>,
    /// Affected static `AirspaceKey` when activating/restricting charted SUA.
    #[serde(default)]
    pub affected_airspace_key: Option<String>,
    /// Classification.
    pub classification: NmsClassification,
    /// Subject keyword.
    pub keyword: NmsKeyword,
    /// Operational severity.
    pub severity: NmsSeverity,
    /// Effective start RFC-3339 timestamp.
    pub effective_start_utc: String,
    /// Optional effective end RFC-3339 timestamp.
    #[serde(default)]
    pub effective_end_utc: Option<String>,
    /// Whether end time is estimated.
    #[serde(default)]
    pub end_is_estimated: bool,
    /// Permanent until cancelled or replaced.
    #[serde(default)]
    pub is_permanent: bool,
    /// Schedule text as published.
    #[serde(default)]
    pub schedule_text: String,
    /// Cancellation flag.
    #[serde(default)]
    pub cancelled: bool,
    /// Lower limit in feet.
    #[serde(default)]
    pub lower_ft: Option<i32>,
    /// Lower datum.
    #[serde(default)]
    pub lower_altitude_datum: Option<NmsAltitudeDatum>,
    /// Upper limit in feet.
    #[serde(default)]
    pub upper_ft: Option<i32>,
    /// Upper datum.
    #[serde(default)]
    pub altitude_datum: Option<NmsAltitudeDatum>,
    /// Condition text.
    #[serde(default)]
    pub text: String,
    /// Raw issued NOTAM string.
    #[serde(default)]
    pub raw_text: String,
    /// Plain-language decode if provided.
    #[serde(default)]
    pub plain_text: String,
    /// Footprint geometry.
    #[serde(default)]
    pub geometry: Option<NmsGeometry>,
    /// Structured `world-notices` JSON mirror.
    #[serde(default)]
    pub world_notice: Option<Value>,
    /// Source modification RFC-3339 timestamp.
    pub last_updated_utc: String,
}

/// Wire withdrawal tombstone emitted by `nms-relay` (supports both full server shape and compact shape).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NmsTombstone {
    /// Exact `nms-relay` tombstone shape `{ notam, cancelled_at_utc, replaced_by }`.
    Server {
        /// Cancelled NOTAM snapshot.
        notam: Box<NmsNotamItem>,
        /// Cancellation RFC-3339 timestamp.
        cancelled_at_utc: String,
        /// Replacement `notam_id` for `NOTAMR`.
        #[serde(default)]
        replaced_by: Option<String>,
    },
    /// Compact flat tombstone `{ canonical_key / notam_id, withdrawn_utc, reason }`.
    Compact {
        /// Display identifier.
        #[serde(default)]
        notam_id: String,
        /// Canonical key string.
        #[serde(default)]
        canonical_key: String,
        /// Cancellation RFC-3339 timestamp.
        withdrawn_utc: String,
        /// Reason string.
        #[serde(default)]
        reason: String,
    },
}

/// Full JSON response envelope from `~/sokoly-cloud` `nms-relay`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NmsEnvelope {
    /// Server confirmation time (RFC-3339).
    pub as_of_utc: String,
    /// High-water cursor timestamp (RFC-3339) to pass as `since` on the next poll.
    #[serde(default)]
    pub cursor_utc: Option<String>,
    /// True when items represent incremental changes since the caller's cursor.
    #[serde(default)]
    pub delta: bool,
    /// Whether the relay considers the feed stale.
    #[serde(default)]
    pub stale: bool,
    /// Server cache age in seconds.
    #[serde(default)]
    pub cache_age_s: i64,
    /// Primary source tag (`"faa_nms"`).
    #[serde(default)]
    pub source: String,
    /// All active upstream source tags merged by the server.
    #[serde(default)]
    pub sources: Vec<String>,
    /// `"complete"` or `"partial"`.
    #[serde(default)]
    pub coverage: String,
    /// `"ok"` or upstream error code.
    #[serde(default)]
    pub upstream_status: String,
    /// Active / updated NOTAM items.
    #[serde(default)]
    pub items: Vec<NmsNotamItem>,
    /// Retired NOTAM tombstones.
    #[serde(default)]
    pub tombstones: Vec<NmsTombstone>,
}
