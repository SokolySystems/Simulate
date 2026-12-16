//! Provisional JSON mirror parser for `nms-relay` `item.world_notice` payloads.
//!
//! `world-notices` does not derive `serde`, so `sokoly-cloud` `nms-relay` emits a JSON
//! mirror (`item.world_notice`) shaped like `SurfaceClosureNotice`, `SuaActivationNotice`,
//! or `TfrNotice` with string keys parsed via `world_notices::*Key::parse` and
//! `valid: { from_unix_s, until_unix_s }` converted through
//! [`DecimalYear::from_unix_seconds`].
//!
//! `world_notice.id` omits the leading `'!'` of raw `notam_id` because
//! [`NoticeId::parse`] rejects `'!'`. `affected_airspace_key` uses the canonical
//! `AirspaceKey` form (for example `"WALKER LO MOA"`, `"R-4006"`), while
//! `/v1/nms/*?airspaceKeys=...` queries also accept Flightbag-style keys such as
//! `"MOA_WALKER_LO"`.

use serde::Deserialize;
use serde_json::Value;
use world_core::{DecimalYear, GeodeticPosition, ValidityWindow};
use world_notices::{
    AirspaceKey, ClosureStatus, FacilityKey, LateralShape, NoticeAltitude, NoticeError, NoticeId,
    RunwayKey, SuaActivationNotice, SuaKind, SurfaceClosureNotice, SurfaceElement, TfrKind,
    TfrNotice, VerticalBand,
};

/// Decoded operational notice produced from `item.world_notice` or `NmsNotamItem`.
#[derive(Clone, Debug, PartialEq)]
pub enum NmsWorldNotice {
    /// Aerodrome or runway surface closure/restriction notice.
    SurfaceClosure(SurfaceClosureNotice),
    /// Special Use Airspace hot-window activation notice.
    SuaActivation(SuaActivationNotice),
    /// Temporary Flight Restriction volume notice.
    Tfr(TfrNotice),
}

/// Outer `nms-relay` item envelope containing `notam_id`, `affected_airspace_key`,
/// and provisional `world_notice`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct NmsNotamItemMirror {
    /// Raw NMS NOTAM identifier (for example `"!FDC 4/1234"`).
    #[serde(default)]
    pub notam_id: Option<String>,
    /// Optional aerodrome facility identifier.
    #[serde(default)]
    pub facility: Option<String>,
    /// Canonical `AirspaceKey` string when applicable (`"WALKER LO MOA"`, `"R-4006"`).
    #[serde(default)]
    pub affected_airspace_key: Option<String>,
    /// Provisional `world-notices` JSON mirror object.
    #[serde(default)]
    pub world_notice: Option<Value>,
}

/// Errors returned while converting a provisional `nms-relay` `world_notice` JSON mirror
/// into typed `world_notices` values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NmsMirrorError {
    /// Input could not be parsed as JSON.
    InvalidJson,
    /// Required JSON field was missing or had an unexpected type.
    MissingOrInvalidField(&'static str),
    /// Validity window had missing timestamps or `until_unix_s < from_unix_s`.
    InvalidValidityWindow,
    /// `world-notices` key or geometry validation failed.
    Notice(NoticeError),
}

impl core::fmt::Display for NmsMirrorError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidJson => f.write_str("invalid JSON in NMS world_notice mirror"),
            Self::MissingOrInvalidField(name) => {
                write!(
                    f,
                    "missing or invalid field '{name}' in NMS world_notice mirror"
                )
            }
            Self::InvalidValidityWindow => f.write_str("invalid validity window timestamps"),
            Self::Notice(err) => write!(f, "notice validation error: {err:?}"),
        }
    }
}

impl std::error::Error for NmsMirrorError {}

impl From<NoticeError> for NmsMirrorError {
    fn from(err: NoticeError) -> Self {
        Self::Notice(err)
    }
}

/// Parses a standalone JSON string containing a `world_notice` mirror object.
pub fn parse_world_notice_json(json: &str) -> Result<NmsWorldNotice, NmsMirrorError> {
    let value: Value = serde_json::from_str(json).map_err(|_| NmsMirrorError::InvalidJson)?;
    parse_world_notice_value(&value)
}

/// Parses an `NmsNotamItemMirror`'s `world_notice` field, validating `affected_airspace_key`
/// when present.
pub fn parse_notam_item_mirror(
    item: &NmsNotamItemMirror,
) -> Result<(Option<AirspaceKey>, Option<NmsWorldNotice>), NmsMirrorError> {
    let airspace_key = match item.affected_airspace_key.as_deref() {
        Some(raw) => Some(AirspaceKey::parse(raw)?),
        None => None,
    };
    let notice = match item.world_notice.as_ref() {
        Some(value) => Some(parse_world_notice_value(value)?),
        None => None,
    };
    Ok((airspace_key, notice))
}

/// Normalizes either a canonical `AirspaceKey` (`"WALKER LO MOA"`, `"R-4006"`) or an
/// `airspaceKeys` query alias (`"MOA_WALKER_LO"`) into an [`AirspaceKey`].
pub fn parse_airspace_key_or_alias(raw: &str) -> Result<AirspaceKey, NmsMirrorError> {
    let trimmed = raw.trim();
    if let Ok(direct) = AirspaceKey::parse(trimmed) {
        return Ok(direct);
    }
    if let Some(rest) = trimmed.strip_prefix("MOA_") {
        let candidate = format!("{} MOA", rest.replace('_', " "));
        return Ok(AirspaceKey::parse(&candidate)?);
    }
    let normalized = trimmed.replace('_', " ");
    Ok(AirspaceKey::parse(&normalized)?)
}

/// Converts a JSON [`Value`] representing `item.world_notice` into [`NmsWorldNotice`].
///
/// Expects `sokoly-cloud` `nms-relay`'s externally-tagged `WorldNotice` shape:
/// `{"surface_closure": ...}`, `{"sua_activation": ...}`, or `{"tfr": ...}`.
pub fn parse_world_notice_value(value: &Value) -> Result<NmsWorldNotice, NmsMirrorError> {
    let obj = value
        .as_object()
        .ok_or(NmsMirrorError::MissingOrInvalidField("root"))?;
    if obj.len() != 1 {
        return Err(NmsMirrorError::MissingOrInvalidField("notice_variant"));
    }
    if let Some(inner) = obj.get("surface_closure").and_then(Value::as_object) {
        return Ok(NmsWorldNotice::SurfaceClosure(parse_surface_closure(
            inner,
        )?));
    }
    if let Some(inner) = obj.get("sua_activation").and_then(Value::as_object) {
        return Ok(NmsWorldNotice::SuaActivation(parse_sua_activation(inner)?));
    }
    if let Some(inner) = obj.get("tfr").and_then(Value::as_object) {
        return Ok(NmsWorldNotice::Tfr(parse_tfr(inner)?));
    }
    Err(NmsMirrorError::MissingOrInvalidField("notice_variant"))
}

fn parse_surface_closure(
    obj: &serde_json::Map<String, Value>,
) -> Result<SurfaceClosureNotice, NmsMirrorError> {
    let id = parse_notice_id(require_str(obj, "id")?)?;
    let facility = FacilityKey::parse(require_str(obj, "facility")?)?;
    let element_val = obj
        .get("element")
        .ok_or(NmsMirrorError::MissingOrInvalidField("element"))?;
    let element = parse_surface_element(element_val)?;
    let status = parse_closure_status(require_str(obj, "status")?)?;
    let valid = parse_validity(obj)?;
    let cancelled = optional_bool(obj, "cancelled", false)?;
    Ok(SurfaceClosureNotice {
        id,
        facility,
        element,
        status,
        valid,
        cancelled,
    })
}

fn parse_sua_activation(
    obj: &serde_json::Map<String, Value>,
) -> Result<SuaActivationNotice, NmsMirrorError> {
    let id = parse_notice_id(require_str(obj, "id")?)?;
    let airspace = AirspaceKey::parse(require_str(obj, "airspace")?)?;
    let kind = parse_sua_kind(require_str(obj, "kind")?)?;
    let vertical = parse_vertical_band(obj)?;
    let valid = parse_validity(obj)?;
    let cancelled = optional_bool(obj, "cancelled", false)?;
    Ok(SuaActivationNotice {
        id,
        airspace,
        kind,
        vertical,
        valid,
        cancelled,
    })
}

fn parse_tfr(obj: &serde_json::Map<String, Value>) -> Result<TfrNotice, NmsMirrorError> {
    let id = parse_notice_id(require_str(obj, "id")?)?;
    let kind = parse_tfr_kind(require_str(obj, "kind")?)?;
    let lateral_val = obj
        .get("lateral")
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral"))?;
    let lateral = parse_lateral_shape(lateral_val)?;
    lateral.validate()?;
    let vertical = parse_vertical_band(obj)?;
    let valid = parse_validity(obj)?;
    let cancelled = optional_bool(obj, "cancelled", false)?;
    Ok(TfrNotice {
        id,
        kind,
        lateral,
        vertical,
        valid,
        cancelled,
        provenance: None,
    })
}

fn parse_notice_id(raw: &str) -> Result<NoticeId, NmsMirrorError> {
    let cleaned = raw.trim().strip_prefix('!').unwrap_or(raw.trim());
    Ok(NoticeId::parse(cleaned)?)
}

fn parse_surface_element(val: &Value) -> Result<SurfaceElement, NmsMirrorError> {
    if let Some(s) = val.as_str() {
        return match s.to_ascii_lowercase().as_str() {
            "aerodrome" => Ok(SurfaceElement::Aerodrome),
            "taxiway" => Ok(SurfaceElement::Taxiway),
            "apron" => Ok(SurfaceElement::Apron),
            _ => Err(NmsMirrorError::MissingOrInvalidField("element")),
        };
    }
    let obj = val
        .as_object()
        .ok_or(NmsMirrorError::MissingOrInvalidField("element"))?;
    let runway_str = obj
        .get("runway")
        .or_else(|| obj.get("Runway"))
        .and_then(Value::as_str)
        .ok_or(NmsMirrorError::MissingOrInvalidField("element.runway"))?;
    Ok(SurfaceElement::Runway(RunwayKey::parse(runway_str)?))
}

fn parse_closure_status(raw: &str) -> Result<ClosureStatus, NmsMirrorError> {
    match raw.to_ascii_lowercase().as_str() {
        "closed" => Ok(ClosureStatus::Closed),
        "restricted" => Ok(ClosureStatus::Restricted),
        "contaminated" => Ok(ClosureStatus::Contaminated),
        _ => Err(NmsMirrorError::MissingOrInvalidField("status")),
    }
}

fn parse_sua_kind(raw: &str) -> Result<SuaKind, NmsMirrorError> {
    match raw.to_ascii_lowercase().as_str() {
        "moa" => Ok(SuaKind::Moa),
        "restricted" => Ok(SuaKind::Restricted),
        "warning" => Ok(SuaKind::Warning),
        "alert" => Ok(SuaKind::Alert),
        "prohibited" => Ok(SuaKind::Prohibited),
        "controlled_firing" | "controlledfiring" => Ok(SuaKind::ControlledFiring),
        _ => Err(NmsMirrorError::MissingOrInvalidField("kind")),
    }
}

fn parse_tfr_kind(raw: &str) -> Result<TfrKind, NmsMirrorError> {
    match raw.to_ascii_lowercase().as_str() {
        "vip" => Ok(TfrKind::Vip),
        "hazard_disaster" | "hazarddisaster" => Ok(TfrKind::HazardDisaster),
        "stadium_sporting" | "stadiumsporting" => Ok(TfrKind::StadiumSporting),
        "space_operations" | "spaceoperations" => Ok(TfrKind::SpaceOperations),
        "security_defense" | "securitydefense" => Ok(TfrKind::SecurityDefense),
        "aerial_demonstration" | "aerialdemonstration" => Ok(TfrKind::AerialDemonstration),
        "special" => Ok(TfrKind::Special),
        _ => Err(NmsMirrorError::MissingOrInvalidField("kind")),
    }
}

fn parse_validity(obj: &serde_json::Map<String, Value>) -> Result<ValidityWindow, NmsMirrorError> {
    let valid_obj = obj
        .get("valid")
        .and_then(Value::as_object)
        .ok_or(NmsMirrorError::MissingOrInvalidField("valid"))?;
    let from_unix_s = valid_obj
        .get("from_unix_s")
        .and_then(Value::as_i64)
        .ok_or(NmsMirrorError::MissingOrInvalidField("valid.from_unix_s"))?;
    let until_unix_s = valid_obj
        .get("until_unix_s")
        .and_then(Value::as_i64)
        .ok_or(NmsMirrorError::MissingOrInvalidField("valid.until_unix_s"))?;
    if until_unix_s < from_unix_s {
        return Err(NmsMirrorError::InvalidValidityWindow);
    }
    Ok(ValidityWindow {
        from: DecimalYear::from_unix_seconds(from_unix_s),
        until: DecimalYear::from_unix_seconds(until_unix_s),
    })
}

fn parse_vertical_band(
    obj: &serde_json::Map<String, Value>,
) -> Result<VerticalBand, NmsMirrorError> {
    let band = obj
        .get("vertical")
        .and_then(Value::as_object)
        .ok_or(NmsMirrorError::MissingOrInvalidField("vertical"))?;
    let floor_val = band
        .get("floor")
        .ok_or(NmsMirrorError::MissingOrInvalidField("vertical.floor"))?;
    let ceiling_val = band
        .get("ceiling")
        .ok_or(NmsMirrorError::MissingOrInvalidField("vertical.ceiling"))?;
    Ok(VerticalBand {
        floor: parse_altitude(floor_val, "vertical.floor")?,
        ceiling: parse_altitude(ceiling_val, "vertical.ceiling")?,
    })
}

fn parse_altitude(val: &Value, field: &'static str) -> Result<NoticeAltitude, NmsMirrorError> {
    if let Some(s) = val.as_str() {
        if s.eq_ignore_ascii_case("surface") {
            return Ok(NoticeAltitude::Surface);
        }
        return Err(NmsMirrorError::MissingOrInvalidField(field));
    }
    let obj = val
        .as_object()
        .ok_or(NmsMirrorError::MissingOrInvalidField(field))?;
    if let Some(m) = obj
        .get("geometric_msl")
        .or_else(|| obj.get("GeometricMsl"))
        .and_then(Value::as_f64)
    {
        return Ok(NoticeAltitude::GeometricMsl(m));
    }
    if let Some(fl) = obj
        .get("flight_level")
        .or_else(|| obj.get("FlightLevel"))
        .and_then(Value::as_u64)
    {
        let fl_u16 = u16::try_from(fl).map_err(|_| NmsMirrorError::MissingOrInvalidField(field))?;
        return Ok(NoticeAltitude::FlightLevel(fl_u16));
    }
    Err(NmsMirrorError::MissingOrInvalidField(field))
}

fn parse_lateral_shape(val: &Value) -> Result<LateralShape, NmsMirrorError> {
    let obj = val
        .as_object()
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral"))?;
    if obj.len() != 1 {
        return Err(NmsMirrorError::MissingOrInvalidField("lateral"));
    }
    if let Some(circle) = obj.get("circle").and_then(Value::as_object) {
        return parse_circle(circle);
    }
    if let Some(polygon) = obj.get("polygon").and_then(Value::as_object) {
        return parse_polygon(polygon);
    }
    Err(NmsMirrorError::MissingOrInvalidField("lateral"))
}

fn parse_circle(obj: &serde_json::Map<String, Value>) -> Result<LateralShape, NmsMirrorError> {
    let lat = obj.get("latitude_deg").and_then(Value::as_f64).ok_or(
        NmsMirrorError::MissingOrInvalidField("lateral.latitude_deg"),
    )?;
    let lon = obj.get("longitude_deg").and_then(Value::as_f64).ok_or(
        NmsMirrorError::MissingOrInvalidField("lateral.longitude_deg"),
    )?;
    let radius_m = obj
        .get("radius_m")
        .and_then(Value::as_f64)
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral.radius_m"))?;
    Ok(LateralShape::Circle {
        center: GeodeticPosition::wgs84(lat, lon, 0.0),
        radius_m,
    })
}

fn parse_polygon(obj: &serde_json::Map<String, Value>) -> Result<LateralShape, NmsMirrorError> {
    let arr = obj
        .get("vertices")
        .and_then(Value::as_array)
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral.vertices"))?;
    let mut vertices = Vec::with_capacity(arr.len());
    for item in arr {
        vertices.push(parse_lat_lon_pair(item)?);
    }
    Ok(LateralShape::Polygon { vertices })
}

fn parse_lat_lon_pair(val: &Value) -> Result<GeodeticPosition, NmsMirrorError> {
    let pair = val
        .as_array()
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral.vertices"))?;
    if pair.len() != 2 {
        return Err(NmsMirrorError::MissingOrInvalidField("lateral.vertices"));
    }
    let lat = pair
        .first()
        .and_then(Value::as_f64)
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral.vertices"))?;
    let lon = pair
        .get(1)
        .and_then(Value::as_f64)
        .ok_or(NmsMirrorError::MissingOrInvalidField("lateral.vertices"))?;
    Ok(GeodeticPosition::wgs84(lat, lon, 0.0))
}

fn require_str<'a>(
    obj: &'a serde_json::Map<String, Value>,
    key: &'static str,
) -> Result<&'a str, NmsMirrorError> {
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or(NmsMirrorError::MissingOrInvalidField(key))
}

fn optional_bool(
    obj: &serde_json::Map<String, Value>,
    key: &'static str,
    default: bool,
) -> Result<bool, NmsMirrorError> {
    match obj.get(key) {
        None => Ok(default),
        Some(val) => val
            .as_bool()
            .ok_or(NmsMirrorError::MissingOrInvalidField(key)),
    }
}

#[cfg(test)]
#[path = "nms_mirror_tests.rs"]
mod tests;
