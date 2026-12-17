//! User-bound aircraft profile combining ICAO equipment, MEL state, Field 18 defaults, SAR, and performance.

pub mod code_docs;
pub mod equipment;
pub mod sar;
pub mod surveillance;

use serde::{Deserialize, Serialize};

use crate::error::{ValidationField, ValidationIssue};
use crate::icao::{
    CruisingLevel, CruisingSpeed, DurationHm, Field18, FlightRules, normalize_alnum,
};
use crate::identity::UserId;

pub use code_docs::{IcaoCodeCatalog, IcaoCodeDoc, vehicle_code_catalog};

pub use equipment::{ComNavCode, ComNavEquipment, EquipmentToggle};
pub use sar::{Dinghies, EmergencyRadios, LifeJackets, SurvivalAndAppearance, SurvivalEquipment};
pub use surveillance::{
    Adsb1090Code, AdsbUatCode, AdsbVdl4Code, SurveillanceEquipment, TransponderCode,
};

/// Unique identifier for a user-owned aircraft profile.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VehicleId(String);

impl VehicleId {
    /// Creates a validated [`VehicleId`].
    ///
    /// # Errors
    ///
    /// Returns an error message if `raw` trims to empty.
    pub fn new(raw: impl Into<String>) -> Result<Self, String> {
        let trimmed = raw.into().trim().to_owned();
        if trimmed.is_empty() {
            return Err("Vehicle identifier must not be empty.".to_owned());
        }
        Ok(Self(trimmed))
    }

    /// Returns the raw identifier string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn unchecked(raw: &str) -> Self {
        Self(raw.to_owned())
    }
}

/// ICAO Item 9 Wake Turbulence Category (audit A-06).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WakeTurbulenceCategory {
    /// `L` — Maximum certificated takeoff weight 15,000 lb or less.
    #[serde(rename = "L")]
    #[default]
    Light,
    /// `M` — Greater than 15,000 lb and less than 300,000 lb.
    #[serde(rename = "M")]
    Medium,
    /// `H` — At least 300,000 lb.
    #[serde(rename = "H")]
    Heavy,
}

impl WakeTurbulenceCategory {
    /// All three supported wake turbulence categories.
    pub const ALL: [Self; 3] = [Self::Light, Self::Medium, Self::Heavy];

    /// Single-letter ICAO code (`L`, `M`, `H`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "L",
            Self::Medium => "M",
            Self::Heavy => "H",
        }
    }

    /// Parses `"L"`, `"M"`, or `"H"` case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "L" => Some(Self::Light),
            "M" => Some(Self::Medium),
            "H" => Some(Self::Heavy),
            _ => None,
        }
    }

    /// Assigns default wake turbulence based on common ICAO type designators when unspecified.
    #[must_use]
    pub fn infer_from_icao_type(icao_type: &str) -> Self {
        let up = icao_type.trim().to_ascii_uppercase();
        if matches!(
            up.as_str(),
            "A332"
                | "A333"
                | "A339"
                | "A343"
                | "A359"
                | "A35K"
                | "A388"
                | "B744"
                | "B748"
                | "B763"
                | "B764"
                | "B772"
                | "B77W"
                | "B788"
                | "B789"
                | "B78X"
                | "MD11"
        ) {
            return Self::Heavy;
        }
        if matches!(
            up.as_str(),
            "A20N"
                | "A319"
                | "A320"
                | "A321"
                | "B737"
                | "B738"
                | "B739"
                | "B38M"
                | "B752"
                | "C56X"
                | "C680"
                | "C750"
                | "CL35"
                | "CL60"
                | "CRJ7"
                | "CRJ9"
                | "E170"
                | "E190"
                | "G550"
                | "G650"
                | "GLF5"
                | "PC24"
        ) {
            return Self::Medium;
        }
        Self::Light
    }
}

/// ICAO Item 9 Aircraft Type Designator (`C172`, `SR22`, or `ZZZZ` with `TYP/`, audit B-03).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum AircraftTypeDesignator {
    /// Standard ICAO 8643 designator: 1 letter followed by 1..=3 alphanumeric characters.
    Icao(String),
    /// Non-standard aircraft (`ZZZZ`), requiring a `TYP/` description in Field 18 (B-03).
    Zzzz {
        /// Plain-language aircraft type description written into Field 18 `TYP/`.
        description: String,
    },
}

impl AircraftTypeDesignator {
    /// Parses an ICAO type designator or `ZZZZ`.
    #[must_use]
    pub fn parse(raw: &str, typ_description: Option<&str>) -> Self {
        let clean = normalize_alnum(raw, 4);
        if clean == "ZZZZ" {
            return Self::Zzzz {
                description: typ_description.unwrap_or("").trim().to_owned(),
            };
        }
        Self::Icao(clean)
    }

    /// Item 9 string (`C172` or `ZZZZ`).
    #[must_use]
    pub fn item9_code(&self) -> String {
        match self {
            Self::Icao(code) => normalize_alnum(code, 4),
            Self::Zzzz { .. } => "ZZZZ".to_owned(),
        }
    }

    /// Returns the `TYP/` value if `ZZZZ` is used.
    #[must_use]
    pub fn field18_typ(&self) -> Option<String> {
        match self {
            Self::Icao(_) => None,
            Self::Zzzz { description } => {
                let trimmed = description.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }
        }
    }

    /// Validates Item 9 format (`[A-Z][A-Z0-9]{1,3}`) and `ZZZZ` -> `TYP/` requirement (B-03).
    #[must_use]
    pub fn validate(&self, field18_typ: Option<&str>) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        match self {
            Self::Icao(code) => {
                let norm = normalize_alnum(code, 4);
                let first_alpha = norm
                    .as_bytes()
                    .first()
                    .is_some_and(|b| b.is_ascii_alphabetic());
                if !(2..=4).contains(&norm.len()) || !first_alpha {
                    issues.push(ValidationIssue::error(
                        ValidationField::AircraftType,
                        "invalid_aircraft_type",
                        "Aircraft Type (Item 9) must be 1 letter followed by 1 to 3 alphanumeric characters (or ZZZZ).",
                    ));
                }
            }
            Self::Zzzz { description } => {
                let has_typ = !description.trim().is_empty()
                    || field18_typ.is_some_and(|t| !t.trim().is_empty());
                if !has_typ {
                    issues.push(ValidationIssue::error(
                        ValidationField::Field18Typ,
                        "missing_typ_for_zzzz",
                        "Aircraft Type 'ZZZZ' requires a TYP/ aircraft description in Field 18.",
                    ));
                }
            }
        }
        issues
    }
}

/// Core airframe identity attributes of a user's aircraft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VehicleIdentity {
    /// Official aircraft registration / tail number (`N172SP`, 2..=7 alnum).
    pub registration: String,
    /// Optional operational callsign (`SOK172`). When selected as Item 7, `REG/` is populated automatically.
    pub default_callsign: Option<String>,
    /// ICAO type designator (`C172` or `ZZZZ`).
    pub aircraft_type: AircraftTypeDesignator,
    /// Wake turbulence category (`L`, `M`, `H`).
    pub wake_turbulence: WakeTurbulenceCategory,
    /// Optional 6-hex-digit ICAO 24-bit Mode S address (populates `CODE/` and GDL-90 ownship filter).
    pub icao24_hex: Option<String>,
    /// Optional aircraft home base overriding the pilot default in `pilotData`.
    pub home_base: Option<String>,
}

/// Installed avionics with per-unit MEL serviceability switches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvionicsEquipment {
    /// Field 10a Com/Nav/Approach codes.
    pub com_nav: ComNavEquipment,
    /// Field 10b Surveillance codes.
    pub surveillance: SurveillanceEquipment,
}

/// Default Field 18 aircraft capabilities merged into newly created flight-plan drafts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field18Defaults {
    /// `PBN/` capability codes (max 8).
    pub pbn: Vec<String>,
    /// `NAV/` text.
    pub nav: Option<String>,
    /// `COM/` text.
    pub com: Option<String>,
    /// `DAT/` text.
    pub dat: Option<String>,
    /// `SUR/` text.
    pub sur: Option<String>,
    /// `SEL/` SELCAL code.
    pub sel: Option<String>,
    /// `OPR/` operator name/designator.
    pub opr: Option<String>,
    /// `ORGN/` 8-letter AFTN originator.
    pub orgn: Option<String>,
    /// `PER/` aircraft approach performance category (`A..=E | H`).
    pub per: Option<String>,
}

impl Field18Defaults {
    /// Applies aircraft defaults onto a fresh [`Field18`] without inventing unconfigured fields (A-15).
    #[must_use]
    pub fn to_field18(&self, identity: &VehicleIdentity) -> Field18 {
        Field18 {
            pbn: self.pbn.clone(),
            nav: self.nav.clone(),
            com: self.com.clone(),
            dat: self.dat.clone(),
            sur: self.sur.clone(),
            sel: self.sel.clone(),
            typ: identity.aircraft_type.field18_typ(),
            code: identity
                .icao24_hex
                .as_deref()
                .map(|c| c.trim().to_ascii_uppercase())
                .filter(|c| !c.is_empty()),
            opr: self.opr.clone(),
            orgn: self.orgn.clone(),
            per: self.per.clone(),
            ..Field18::default()
        }
    }
}

/// Cruise performance and fuel figures (syncable from `pilotage_aircraft` or manual entry).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VehiclePerformance {
    /// Planned cruise TAS / Mach.
    pub cruise_speed: CruisingSpeed,
    /// Planned default cruise level.
    pub default_level: CruisingLevel,
    /// Default flight rules (`VFR` or `IFR`).
    pub default_flight_rules: FlightRules,
    /// Planned cruise fuel burn in litres per hour.
    pub fuel_flow_lph: f64,
    /// Optional usable fuel capacity in litres.
    pub usable_fuel_l: Option<f64>,
}

impl Default for VehiclePerformance {
    fn default() -> Self {
        Self {
            cruise_speed: CruisingSpeed::Knots(115),
            default_level: CruisingLevel::AltitudeHundredsFt(55),
            default_flight_rules: FlightRules::Vfr,
            fuel_flow_lph: 34.0,
            usable_fuel_l: Some(200.0),
        }
    }
}

impl VehiclePerformance {
    /// Computes usable fuel endurance from `usable_fuel_l` (or explicit `fuel_on_board_l`).
    #[must_use]
    pub fn estimated_endurance(&self, fuel_on_board_l: Option<f64>) -> Option<DurationHm> {
        let fuel = fuel_on_board_l.or(self.usable_fuel_l)?;
        if !fuel.is_finite()
            || !self.fuel_flow_lph.is_finite()
            || fuel <= 0.0
            || self.fuel_flow_lph <= 0.0
        {
            return None;
        }
        let total_minutes = ((fuel / self.fuel_flow_lph) * 60.0)
            .floor()
            .clamp(1.0, 5999.0) as u16;
        Some(DurationHm { total_minutes })
    }
}

/// Complete user-owned aircraft profile (replaces swift-only `UserAircraftProfile`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserVehicle {
    /// Stable vehicle UUID/identifier.
    pub id: VehicleId,
    /// Owning user identifier.
    pub owner_user_id: UserId,
    /// Friendly display name (e.g. `"Skyhawk 172SP"`).
    pub display_name: String,
    /// Whether this aircraft is the user's default selection.
    pub is_default: bool,
    /// Airframe identity (registration, callsign, type, wake, ICAO24).
    pub identity: VehicleIdentity,
    /// Installed Field 10a/10b avionics with MEL serviceability toggles.
    pub avionics: AvionicsEquipment,
    /// Aircraft Field 18 capabilities & metadata.
    pub field18_defaults: Field18Defaults,
    /// Exterior color & Item 19 survival equipment.
    pub sar: SurvivalAndAppearance,
    /// Cruise speed, level, fuel burn, and usable fuel.
    pub performance: VehiclePerformance,
}

impl UserVehicle {
    /// Validates the aircraft profile fields, surfacing actionable issues.
    #[must_use]
    pub fn validate(&self, require_color: bool) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let reg = normalize_alnum(&self.identity.registration, 7);
        if reg.len() < 2 {
            issues.push(ValidationIssue::error(
                ValidationField::AircraftId,
                "invalid_registration",
                "Aircraft registration must be 2 to 7 alphanumeric characters.",
            ));
        }
        issues.extend(self.identity.aircraft_type.validate(None));
        issues.extend(self.avionics.com_nav.validate());
        if require_color && self.sar.color_and_markings.trim().is_empty() {
            issues.push(ValidationIssue::error(
                ValidationField::AircraftColor,
                "missing_aircraft_color",
                "Aircraft Color & Marking is required before filing a flight plan.",
            ));
        }
        issues.extend(self.sar.validate_dinghies());
        issues
    }
}
