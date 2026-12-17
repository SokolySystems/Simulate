//! Data transfer types and frequency resolution helpers for airspace & airport inspection.

use flightbag_core::{
    AirspaceClassification, CommFrequencyRecord, CommFrequencyRole, CommIndex,
    ControlledAirspaceClass, ControlledLocalType,
};
use serde::Serialize;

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
    /// Lower altitude in feet, unused for an unspecified datum.
    pub lower_ft: i32,
    /// Upper altitude in feet, nominal only for `unl`, `aa` and `unspecified`.
    pub upper_ft: i32,
    /// Lower datum, or `unspecified` when only a boundary structure is known.
    pub lower_datum: String,
    /// Upper datum string.
    pub upper_datum: String,
    /// True when the published lower boundary is open.
    pub lower_exclusive: bool,
    /// True when the published upper boundary is open.
    pub upper_exclusive: bool,
    /// Terrain-relative minimum on the MSL floor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lower_min_agl_ft: Option<i32>,
    /// Terrain-relative minimum on the MSL ceiling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upper_min_agl_ft: Option<i32>,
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
    /// Supplemental operational or 14 CFR § 71.9 exclusion remark when applicable.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remarks: String,
    /// Applicable hemispheric cruising altitude table for FIR/UIR volumes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cruise_table: Option<CruiseTableJson>,
    /// Compact GeoJSON `FeatureCollection` highlighting the airspace polygon(s).
    pub outline_geojson: String,
}

/// Hemispheric cruising altitude rule band (`14 CFR § 91.159` / `§ 91.179` / `ICAO Annex 2`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CruiseTableBandJson {
    /// Flight rules & stratum label (`"VFR (> 3,000' AGL – 17,999' MSL)"`, etc.).
    pub stratum: String,
    /// Eastbound (`000° – 179°`) cruising altitudes.
    pub eastbound: String,
    /// Westbound (`180° – 359°`) cruising altitudes.
    pub westbound: String,
}

/// Applicable cruising altitude table for an FIR / UIR volume.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CruiseTableJson {
    /// Course reference (`"Magnetic Course (14 CFR § 91.159 / § 91.179)"`).
    pub course_basis: String,
    /// Altitude rule bands for this FIR/UIR.
    pub bands: Vec<CruiseTableBandJson>,
}

/// Returns `true` for generic transition/enroute Class E (`CLASS_E5`/`E6`/`OTHER`), while
/// keeping airport surface/extension Class E (`CLASS_E2`/`E3`/`E4`) visible in primary lists.
pub(super) const fn is_background_class_e(classification: AirspaceClassification) -> bool {
    matches!(
        classification,
        AirspaceClassification::Controlled {
            class: ControlledAirspaceClass::ClassE,
            local_type: ControlledLocalType::ClassE5Transition
                | ControlledLocalType::ClassE6Enroute
                | ControlledLocalType::ClassEOther,
        }
    )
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

#[allow(clippy::too_many_arguments)]
pub(in crate::airspace) fn resolve_freqs(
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
