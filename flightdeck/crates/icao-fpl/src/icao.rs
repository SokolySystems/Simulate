//! ICAO Flight Plan data model modules covering Items 7 through 19.

pub mod field18;
pub mod field19;
pub mod location;
pub mod route;
pub mod speed_level;

use serde::{Deserialize, Serialize};

use crate::error::{ValidationField, ValidationIssue};
use crate::vehicle::{AircraftTypeDesignator, WakeTurbulenceCategory};

pub use field18::Field18;
pub use field19::{DurationHm, SupplementaryInfo};
pub use location::{AerodromeLocation, LocationError};
pub use route::{RouteField, RouteToken};
pub use speed_level::{CruisingLevel, CruisingSpeed};

/// Item 8 Flight Rules (`VFR` or `IFR`, audit A-04).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlightRules {
    /// Visual Flight Rules (`VFR`).
    #[serde(rename = "VFR")]
    #[default]
    Vfr,
    /// Instrument Flight Rules (`IFR`).
    #[serde(rename = "IFR")]
    Ifr,
}

impl FlightRules {
    /// Canonical 3-letter ICAO string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vfr => "VFR",
            Self::Ifr => "IFR",
        }
    }

    /// Parses `"VFR"` or `"IFR"` case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "VFR" => Some(Self::Vfr),
            "IFR" => Some(Self::Ifr),
            _ => None,
        }
    }
}

/// Item 8 Flight Type (audit A-05, optional 1-alpha character).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlightType {
    /// `S` — Scheduled air service.
    S,
    /// `N` — Non-scheduled air transport operations.
    N,
    /// `G` — General aviation.
    G,
    /// `M` — Military.
    M,
    /// `D` — Defense Visual Flight Rules (DVFR).
    D,
    /// `X` — Other.
    X,
}

impl FlightType {
    /// Every valid Item 8 Flight Type code.
    pub const ALL: [Self; 6] = [Self::S, Self::N, Self::G, Self::M, Self::D, Self::X];

    /// Single-character ICAO code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::N => "N",
            Self::G => "G",
            Self::M => "M",
            Self::D => "D",
            Self::X => "X",
        }
    }

    /// Parses a single Item 8 flight type code.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "S" => Some(Self::S),
            "N" => Some(Self::N),
            "G" => Some(Self::G),
            "M" => Some(Self::M),
            "D" => Some(Self::D),
            "X" => Some(Self::X),
            _ => None,
        }
    }
}

/// Item 7 Aircraft Identification, distinguishing tail registration from callsign (audit B-04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Item7AircraftId {
    /// Aircraft registration / tail number (`N172SP`).
    Registration(String),
    /// Operational callsign (`SOK172`) paired with tail number for mandatory `REG/` (B-04).
    Callsign {
        /// ATC callsign entered into Item 7.
        callsign: String,
        /// Aircraft registration mark required in Field 18 `REG/`.
        registration: Option<String>,
    },
}

impl Item7AircraftId {
    /// Returns the Item 7 string (`2..=7` alphanumeric chars).
    #[must_use]
    pub fn item7_code(&self) -> String {
        let raw = match self {
            Self::Registration(reg) => reg,
            Self::Callsign { callsign, .. } => callsign,
        };
        normalize_alnum(raw, 7)
    }

    /// Returns the registration required in Field 18 `REG/` when a callsign is used (audit B-04).
    #[must_use]
    pub fn required_field18_reg(&self) -> Option<String> {
        match self {
            Self::Registration(_) => None,
            Self::Callsign { registration, .. } => registration
                .as_deref()
                .map(|r| normalize_alnum(r, 7))
                .filter(|r| !r.is_empty()),
        }
    }

    /// Validates Item 7 length (`2..=7` alnum) and callsign-to-tail requirement (B-04).
    #[must_use]
    pub fn validate(&self, field18_reg: Option<&str>) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let code = self.item7_code();
        if code.len() < 2 || code.len() > 7 {
            issues.push(ValidationIssue::error(
                ValidationField::AircraftId,
                "invalid_aircraft_id",
                "Aircraft ID (Item 7) must be 2 to 7 alphanumeric characters.",
            ));
        }
        if let Self::Callsign { registration, .. } = self {
            let has_reg = registration
                .as_deref()
                .is_some_and(|r| !normalize_alnum(r, 7).is_empty())
                || field18_reg.is_some_and(|r| !normalize_alnum(r, 7).is_empty());
            if !has_reg {
                issues.push(ValidationIssue::error(
                    ValidationField::Field18Reg,
                    "missing_reg_for_callsign",
                    "Filing with a callsign in Item 7 requires the aircraft tail number in Field 18 REG/.",
                ));
            }
        }
        issues
    }
}

/// Normalizes an ASCII alphanumeric identifier up to `max_len`.
#[must_use]
pub fn normalize_alnum(raw: &str, max_len: usize) -> String {
    raw.trim()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_uppercase())
        .take(max_len)
        .collect()
}

/// Normalizes a display tail registration preserving `-` and `+` (e.g. `D-EABC`, `30+45`).
#[must_use]
pub fn normalize_registration_display(raw: &str, max_len: usize) -> String {
    raw.trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '+')
        .map(|ch| ch.to_ascii_uppercase())
        .take(max_len)
        .collect()
}

/// Sanitizes ICAO Item 19 `A/` exterior color & markings to uppercase ASCII alnum, `:`, and single spaces.
#[must_use]
pub fn normalize_color_and_markings(raw: &str, max_len: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_len));
    let mut prev_space = false;
    for ch in raw.chars() {
        let mapped = if ch == '：' { ':' } else { ch };
        if mapped.is_ascii_alphanumeric() || mapped == ':' {
            out.push(mapped.to_ascii_uppercase());
            prev_space = false;
        } else if mapped.is_whitespace() && !out.is_empty() && !prev_space {
            out.push(' ');
            prev_space = true;
        }
        if out.len() >= max_len {
            break;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Helper validating Item 9 aircraft count, type, and wake turbulence category.
#[must_use]
pub fn validate_item9(
    aircraft_count: u8,
    aircraft_type: &AircraftTypeDesignator,
    wake: WakeTurbulenceCategory,
    field18_typ: Option<&str>,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if aircraft_count == 0 || aircraft_count > 99 {
        issues.push(ValidationIssue::error(
            ValidationField::AircraftCount,
            "invalid_aircraft_count",
            "Number of aircraft (Item 9) must be between 1 and 99.",
        ));
    }
    issues.extend(aircraft_type.validate(field18_typ));
    let _ = wake;
    issues
}
