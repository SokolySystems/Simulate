//! Data transfer types and frequency resolution helpers for airspace & airport inspection.

use flightbag_core::{AirspacePolygon, CommFrequencyRecord, CommFrequencyRole, CommIndex};
use serde::Serialize;

use super::super::pmtiles::DecodedAirspaceFeature;
use super::geom::{datum_tag, format_alt_summary, polygons_centroid, polygons_to_geojson};

/// JSON-serializable communication frequency row attached to an inspected airspace or airport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommFrequencyJson {
    /// Short badge code (`"CTR"`, `"APCH"`, `"TWR"`, etc.).
    pub role: String,
    /// Human-readable role label.
    pub label: String,
    /// Formatted VHF/UHF frequency in MHz (`"126.85"`, `"118.30"`, etc.).
    pub freq_mhz: String,
    /// Frequency in kilohertz.
    pub freq_khz: u32,
    /// Facility radio callsign.
    pub callsign: String,
    /// Sectorization / altitude stratum note.
    pub sector: String,
    /// Operating hours.
    pub hours: String,
    /// Optional supplemental remark or phone number.
    pub remark: String,
}

/// JSON-serializable airspace hit returned by point inspection or global catalog search.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InspectedAirspaceHit {
    /// Stable airspace identifier key.
    pub airspace_key: String,
    /// Published FAA NASR identifier.
    pub ident: String,
    /// Display name (`"WALKER LO* MOA"`, `"NEW YORK CLASS B"`, etc.).
    pub name: String,
    /// Single-token class (`"B"`, `"C"`, `"D"`, `"E"`, `"P"`, `"R"`, `"W"`, `"MOA"`, `"A"`).
    pub class_code: String,
    /// Specific FAA subtype (`"CLASS_B"`, `"MOA"`, `"CLASS_E2"`, etc.).
    pub local_type: String,
    /// Lower altitude bound in feet.
    pub lower_ft: i32,
    /// Upper altitude bound in feet.
    pub upper_ft: i32,
    /// Lower datum string (`"sfc"`, `"agl"`, `"msl"`, `"fl"`).
    pub lower_datum: String,
    /// Upper datum string.
    pub upper_datum: String,
    /// Preformatted cockpit altitude summary (`"SFC - 13,499' MSL"`).
    pub altitude_summary: String,
    /// Controlling ATC facility or agency.
    pub agency: String,
    /// Effective operating hours or `"BY NOTAM"`.
    pub hours: String,
    /// True when this volume is an enroute/FIR blanket that should collapse by default on tap.
    pub is_enroute_blanket: bool,
    /// Representative centroid latitude in degrees.
    pub center_lat: f64,
    /// Representative centroid longitude in degrees.
    pub center_lon: f64,
    /// Relevant VHF/UHF ATC frequencies (`6` max).
    pub frequencies: Vec<CommFrequencyJson>,
    /// Compact GeoJSON `FeatureCollection` highlighting the airspace polygon(s).
    pub outline_geojson: String,
}

/// Converts [`CommFrequencyRecord`] values from `FBCOMM01` into JSON-ready rows.
#[must_use]
pub fn comm_records_to_json(recs: &[CommFrequencyRecord]) -> Vec<CommFrequencyJson> {
    recs.iter()
        .map(|r| CommFrequencyJson {
            role: r.role.code().to_owned(),
            label: r.role.label().to_owned(),
            freq_mhz: r.freq_mhz_string(),
            freq_khz: r.freq_khz,
            callsign: r.callsign.clone(),
            sector: r.sector.clone(),
            hours: r.hours.clone(),
            remark: r.remark.clone(),
        })
        .collect()
}

pub(super) fn build_hit_from_feature(
    feat: &DecodedAirspaceFeature,
    query_pt: Option<(f64, f64)>,
    comms: Option<&CommIndex>,
) -> InspectedAirspaceHit {
    let vol = &feat.volume;
    let agency = vol.controlling_agency.clone().unwrap_or_default();
    let hours = vol.hours_of_use.clone().unwrap_or_default();
    let (clat, clon) = polygons_centroid(&vol.polygons).unwrap_or(query_pt.unwrap_or((0.0, 0.0)));
    let (q_lat, q_lon) = query_pt.unwrap_or((clat, clon));
    let freqs = resolve_freqs(
        &feat.freqs_raw,
        &agency,
        &vol.ident,
        q_lat,
        q_lon,
        vol.lower.value_ft,
        vol.upper.value_ft,
        comms,
    );
    let refs: Vec<&AirspacePolygon> = vol.polygons.iter().collect();
    InspectedAirspaceHit {
        airspace_key: feat.raw_airspace_key.clone(),
        ident: vol.ident.clone(),
        name: vol.name.clone(),
        class_code: vol.classification.class_code().to_owned(),
        local_type: vol.classification.local_type_tag().to_owned(),
        lower_ft: vol.lower.value_ft,
        upper_ft: vol.upper.value_ft,
        lower_datum: datum_tag(vol.lower.datum).to_owned(),
        upper_datum: datum_tag(feat.display_upper_datum).to_owned(),
        altitude_summary: format_alt_summary(
            vol.lower.value_ft,
            vol.lower.datum,
            vol.upper.value_ft,
            feat.display_upper_datum,
        ),
        agency,
        hours,
        is_enroute_blanket: feat.is_enroute_blanket,
        center_lat: clat,
        center_lon: clon,
        frequencies: freqs,
        outline_geojson: polygons_to_geojson(&refs),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_freqs(
    freqs_raw: &str,
    agency: &str,
    ident: &str,
    lat_deg: f64,
    lon_deg: f64,
    lower_ft: i32,
    upper_ft: i32,
    comms: Option<&CommIndex>,
) -> Vec<CommFrequencyJson> {
    if !freqs_raw.is_empty() {
        let parsed = parse_inline_freqs(freqs_raw);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    let Some(idx) = comms else {
        return Vec::new();
    };
    let query = if agency.is_empty() { ident } else { agency };
    let recs = idx.agency_frequencies(query, lat_deg, lon_deg, lower_ft, upper_ft, 6);
    comm_records_to_json(&recs)
}

pub(super) fn parse_inline_freqs(raw: &str) -> Vec<CommFrequencyJson> {
    let mut out = Vec::new();
    for part in raw.split(';') {
        let fields: Vec<&str> = part.split('|').collect();
        let (Some(&mhz_str), Some(&role_code)) = (fields.first(), fields.get(1)) else {
            continue;
        };
        let Ok(mhz) = mhz_str.parse::<f64>() else {
            continue;
        };
        let freq_khz = (mhz * 1_000.0).round() as u32;
        let role = role_from_code(role_code);
        out.push(CommFrequencyJson {
            role: role.code().to_owned(),
            label: role.label().to_owned(),
            freq_mhz: mhz_str.to_owned(),
            freq_khz,
            callsign: fields.get(2).copied().unwrap_or("").to_owned(),
            sector: fields.get(3).copied().unwrap_or("").to_owned(),
            hours: String::new(),
            remark: String::new(),
        });
    }
    out
}

const fn role_from_code(code: &str) -> CommFrequencyRole {
    match code.as_bytes() {
        b"ATIS" => CommFrequencyRole::Atis,
        b"AWOS" => CommFrequencyRole::Awos,
        b"CLNC" => CommFrequencyRole::Clearance,
        b"GND" => CommFrequencyRole::Ground,
        b"TWR" => CommFrequencyRole::Tower,
        b"CTAF" => CommFrequencyRole::Ctaf,
        b"UNICOM" => CommFrequencyRole::Unicom,
        b"APCH" => CommFrequencyRole::Approach,
        b"DEP" => CommFrequencyRole::Departure,
        b"CTR" => CommFrequencyRole::Center,
        b"FSS" => CommFrequencyRole::Fss,
        b"EMERG" => CommFrequencyRole::Emergency,
        _ => CommFrequencyRole::Other,
    }
}
