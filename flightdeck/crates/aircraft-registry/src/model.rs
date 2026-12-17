//! Domain data types and error definitions for `aircraft-registry`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Civil aviation registration authority inferred from ICAO Annex 7 nationality marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryAuthority {
    /// United States Federal Aviation Administration (`N`).
    UsFaa,
    /// Civil Aviation Administration of China (`B-xxxx`).
    ChinaCaac,
    /// Taiwan Civil Aeronautics Administration (`B-xxxxx`).
    TaiwanCaa,
    /// Hong Kong Civil Aviation Department (`B-Hxx`, `B-Kxx`, `B-Lxx`).
    HongKongCad,
    /// Macau Civil Aviation Authority (`B-Mxx`).
    MacauAacm,
    /// Germany Luftfahrt-Bundesamt (`D-xxxx`).
    GermanyLba,
    /// German Armed Forces — Bundeswehr (`NN+NN` tactical registration).
    GermanyBundeswehr,
    /// France DGAC (`F-xxxx`).
    FranceDgac,
    /// Switzerland FOCA (`HB-xxx`).
    SwitzerlandFoca,
    /// Austria Austro Control (`OE-xxx`).
    AustriaAustroControl,
    /// Netherlands ILT (`PH-xxx`).
    NetherlandsIlt,
    /// Italy ENAC (`I-xxxx`).
    ItalyEnac,
    /// Spain AESA (`EC-xxx`).
    SpainAesa,
    /// Transport Canada Civil Aviation (`C-Fxxx`, `C-Gxxx`, `C-Ixxx`).
    CanadaTc,
    /// United Kingdom Civil Aviation Authority (`G-xxxx`).
    UkCaa,
    /// Australia Civil Aviation Safety Authority (`VH-xxx`).
    AustraliaCasa,
    /// New Zealand CAA (`ZK-xxx`).
    NewZealandCaa,
    /// Japan Civil Aviation Bureau (`JAxxxx`).
    JapanJcab,
    /// South Korea MOLIT (`HLxxxx`).
    SouthKoreaMolit,
    /// Singapore CAAS (`9V-xxx`).
    SingaporeCaas,
    /// Brazil ANAC (`PP/PR/PS/PT/PU-xxx`).
    BrazilAnac,
    /// Unrecognized or unsupported registration prefix.
    Unknown,
}

impl RegistryAuthority {
    /// Human-readable short authority name for display in EFB editors.
    #[must_use]
    pub fn display_label(self) -> &'static str {
        match self {
            Self::UsFaa => "FAA Registry (US)",
            Self::ChinaCaac => "CAAC Registry (CN)",
            Self::TaiwanCaa => "CAA Registry (TW)",
            Self::HongKongCad => "HKCAD Registry (HK)",
            Self::MacauAacm => "AACM Registry (MO)",
            Self::GermanyLba => "LBA Registry (DE)",
            Self::GermanyBundeswehr => "Bundeswehr (DE)",
            Self::FranceDgac => "DGAC Registry (FR)",
            Self::SwitzerlandFoca => "FOCA Registry (CH)",
            Self::AustriaAustroControl => "Austro Control (AT)",
            Self::NetherlandsIlt => "ILT Registry (NL)",
            Self::ItalyEnac => "ENAC Registry (IT)",
            Self::SpainAesa => "AESA Registry (ES)",
            Self::CanadaTc => "Transport Canada (CA)",
            Self::UkCaa => "UK CAA Registry (GB)",
            Self::AustraliaCasa => "CASA Registry (AU)",
            Self::NewZealandCaa => "NZ CAA Registry (NZ)",
            Self::JapanJcab => "JCAB Registry (JP)",
            Self::SouthKoreaMolit => "MOLIT Registry (KR)",
            Self::SingaporeCaas => "CAAS Registry (SG)",
            Self::BrazilAnac => "ANAC Registry (BR)",
            Self::Unknown => "Unclassified Prefix",
        }
    }

    /// ISO 3166-1 alpha-2 country/territory code, if classified.
    #[must_use]
    pub fn country_iso2(self) -> Option<&'static str> {
        match self {
            Self::UsFaa => Some("US"),
            Self::ChinaCaac => Some("CN"),
            Self::TaiwanCaa => Some("TW"),
            Self::HongKongCad => Some("HK"),
            Self::MacauAacm => Some("MO"),
            Self::GermanyLba | Self::GermanyBundeswehr => Some("DE"),
            Self::FranceDgac => Some("FR"),
            Self::SwitzerlandFoca => Some("CH"),
            Self::AustriaAustroControl => Some("AT"),
            Self::NetherlandsIlt => Some("NL"),
            Self::ItalyEnac => Some("IT"),
            Self::SpainAesa => Some("ES"),
            Self::CanadaTc => Some("CA"),
            Self::UkCaa => Some("GB"),
            Self::AustraliaCasa => Some("AU"),
            Self::NewZealandCaa => Some("NZ"),
            Self::JapanJcab => Some("JP"),
            Self::SouthKoreaMolit => Some("KR"),
            Self::SingaporeCaas => Some("SG"),
            Self::BrazilAnac => Some("BR"),
            Self::Unknown => None,
        }
    }
}

/// Registration status parsed from a civil aviation registry response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordStatus {
    /// Active registration on file.
    Valid,
    /// Reserved registration mark with no active airframe certificate.
    Reserved,
    /// Deregistered / cancelled tail number.
    Deregistered,
    /// Status could not be classified cleanly.
    Unknown,
}

/// Result of offline tail classification and authority routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationClassification {
    /// Raw tail text supplied by caller.
    pub raw_input: String,
    /// Canonical uppercase tail mark (e.g. `N172SP`, `B-12345`, `D-EABC`).
    pub normalized: String,
    /// Classified civil registration authority.
    pub authority: RegistryAuthority,
    /// Display label for the authority.
    pub authority_label: String,
    /// ISO 3166-1 alpha-2 territory code when known.
    pub country_iso2: Option<String>,
    /// Public lookup URL when an online parser exists for this authority.
    pub lookup_url: Option<String>,
    /// Whether `parse_lookup_response` currently supports online lookup for this authority.
    pub supports_online_lookup: bool,
    /// Deterministic offline 24-bit ICAO Mode S hex (`XXXXXX`) when computable (e.g. US `N`-numbers).
    pub mode_s_hex_offline: Option<String>,
    /// Offline airframe class hint encoded in the tail prefix (e.g. German `D-E...` class).
    pub class_hint: Option<String>,
    /// Suggested ICAO Item 9 wake turbulence category (`L`/`M`/`H`/`J`) inferred from tail prefix.
    pub wake_hint: Option<String>,
}

/// Structured aircraft registration details returned by a registry lookup parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AircraftRegistryRecord {
    /// Normalized tail registration mark.
    pub registration: String,
    /// Source civil aviation authority.
    pub authority: RegistryAuthority,
    /// Current registration status.
    pub status: RecordStatus,
    /// Registered airframe manufacturer (trimmed, title/upper normalized as reported).
    pub manufacturer: Option<String>,
    /// Registered airframe model string.
    pub model: Option<String>,
    /// Year of manufacture (`MFR Year`), if listed.
    pub mfr_year: Option<String>,
    /// Registry aircraft category text (e.g. `Fixed Wing Single-Engine`).
    pub aircraft_type_desc: Option<String>,
    /// Registry engine type text (e.g. `Reciprocating`).
    pub engine_type_desc: Option<String>,
    /// Engine manufacturer name.
    pub engine_manufacturer: Option<String>,
    /// Engine model string.
    pub engine_model: Option<String>,
    /// Airworthiness classification (e.g. `Standard`, `Experimental`).
    pub classification: Option<String>,
    /// Manufacturer serial number.
    pub serial_number: Option<String>,
    /// 24-bit ICAO Mode S address in uppercase 6-digit hex (e.g. `A12239`).
    pub mode_s_hex: Option<String>,
    /// Registration expiration date text.
    pub expiration_date: Option<String>,
    /// Suggested ICAO Doc 8643 4-character type code (or `ZZZZ` when non-standard/unknown).
    pub suggested_icao_type: Option<String>,
    /// Suggested ICAO Item 9 wake turbulence category (`L`, `M`, `H`, or `J`).
    pub suggested_wake: Option<String>,
    /// Suggested ICAO Item 18 `TYP/` string when `suggested_icao_type` is `ZZZZ`.
    pub suggested_typ_description: Option<String>,
    /// Human-friendly suggested airframe display name (e.g. `1977 Cessna R172K`).
    pub suggested_display_name: Option<String>,
}

/// Errors returned by registry parsers and validators.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    /// The registration mark is empty or invalid for the target authority.
    #[error("invalid registration: {0}")]
    InvalidRegistration(String),
    /// No record matching the registration was present in the response body.
    #[error("no aircraft record found for {0}")]
    NotFound(String),
    /// Online lookup parsing is not implemented yet for this authority.
    #[error("online registry lookup is not yet supported for {0}")]
    UnsupportedAuthority(String),
    /// The registry HTML/JSON response could not be parsed cleanly.
    #[error("failed to parse registry response: {0}")]
    ParseFailed(String),
}
