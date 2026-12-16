//! Domain DTOs for `FBCIFP01` airways, transitions, legs, procedures, and route splicing.

use serde::{Deserialize, Serialize};

use crate::flight_plan::{FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointKind};

/// Summary header metadata decoded from `FBCIFP01`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpMetadata {
    /// Four-digit AIRAC cycle code (`"2612"`).
    pub airac_code: String,
    /// Number of enroute airway rows (`Table 1`).
    pub airway_count: usize,
    /// Number of enroute airway fix rows (`Table 2`).
    pub airway_fix_count: usize,
    /// Number of airport terminal procedures (`Table 3`).
    pub procedure_count: usize,
    /// Number of procedure transitions (`Table 4`).
    pub transition_count: usize,
    /// Number of procedure legs (`Table 5`).
    pub leg_count: usize,
}

/// Enroute airway header from `Table 1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpAirwaySummary {
    /// Route designator (`"V3"`, `"J60"`, `"Q75"`, `"T218"`).
    pub route_ident: String,
    /// Number of sequential fixes in `Table 2`.
    pub fix_count: usize,
    /// First fix offset index in `Table 2`.
    pub first_fix_index: usize,
}

/// ARINC 424-18 altitude constraint decoded from `Table 5`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CifpAltitudeConstraint {
    /// Unconstrained altitude.
    #[default]
    None,
    /// Cross at exact altitude in feet.
    At {
        /// Constraint altitude in feet.
        feet: i32,
    },
    /// Cross at or above floor altitude in feet.
    AtOrAbove {
        /// Floor altitude in feet.
        feet: i32,
    },
    /// Cross at or below ceiling altitude in feet.
    AtOrBelow {
        /// Ceiling altitude in feet.
        feet: i32,
    },
    /// Cross inside `[lower_feet, upper_feet]`.
    #[serde(rename_all = "camelCase")]
    Between {
        /// Upper bound in feet.
        upper_feet: i32,
        /// Lower bound in feet.
        lower_feet: i32,
    },
}

impl CifpAltitudeConstraint {
    /// Converts to canonical [`WaypointAltitudeConstraint`].
    #[must_use]
    pub fn to_waypoint_constraint(self) -> WaypointAltitudeConstraint {
        match self {
            Self::None => WaypointAltitudeConstraint::None,
            Self::At { feet } => WaypointAltitudeConstraint::At { feet },
            Self::AtOrAbove { feet } => WaypointAltitudeConstraint::AtOrAbove { feet },
            Self::AtOrBelow { feet } => WaypointAltitudeConstraint::AtOrBelow { feet },
            Self::Between {
                upper_feet,
                lower_feet,
            } => WaypointAltitudeConstraint::Between {
                lower_feet: lower_feet.min(upper_feet),
                upper_feet: lower_feet.max(upper_feet),
            },
        }
    }

    /// Formats `@8000 FT`, `+11000 FT`, `-10000 FT`, `6200 FT-10000 FT`, or `FL180`.
    #[must_use]
    pub fn concise_label(self) -> String {
        match self {
            Self::None => String::new(),
            Self::At { feet } => format!("@{}", fmt_cifp_alt(feet)),
            Self::AtOrAbove { feet } => format!("+{}", fmt_cifp_alt(feet)),
            Self::AtOrBelow { feet } => format!("-{}", fmt_cifp_alt(feet)),
            Self::Between {
                upper_feet,
                lower_feet,
            } => format!("{}-{}", fmt_cifp_alt(lower_feet), fmt_cifp_alt(upper_feet)),
        }
    }
}

fn fmt_cifp_alt(ft: i32) -> String {
    if ft >= 18_000 && ft % 100 == 0 {
        format!("FL{}", ft / 100)
    } else {
        format!("{ft} FT")
    }
}

/// Named transition or common core within a CIFP procedure (`Table 4`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpTransitionSummary {
    /// Transition identifier (`"PIYIN"`, `"RW22B"`, `""` for common core).
    pub ident: String,
    /// Phase (`0 = Runway`, `1 = CommonCore`, `2 = EnrouteOrFeeder`).
    pub phase: u8,
    /// ARINC 424 route type byte.
    pub route_type: u8,
    /// Leg count in `Table 5`.
    pub leg_count: usize,
    /// First leg index in `Table 5`.
    pub first_leg_index: usize,
}

/// Decoded procedure leg from `Table 5`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpLegSummary {
    /// Fix identifier (`"MABLE"`, `""` for heading/vector legs).
    pub fix_ident: String,
    /// ARINC 424 2-char path terminator (`"TF"`, `"IF"`, `"VA"`, etc.).
    pub path_terminator: String,
    /// Mapped [`WaypointKind`].
    pub waypoint_kind: WaypointKind,
    /// True if fix coordinates are valid in `Table 5`.
    pub has_coordinates: bool,
    /// Latitude in WGS-84 degrees.
    pub latitude_deg: f64,
    /// Longitude in WGS-84 degrees.
    pub longitude_deg: f64,
    /// Decoded altitude constraint.
    pub altitude_constraint: CifpAltitudeConstraint,
    /// Speed limit in knots (`0` when absent).
    pub speed_limit_kt: usize,
    /// True if part of missed approach.
    pub is_missed_approach: bool,
    /// True if designated IAF.
    pub is_iaf: bool,
    /// True if designated FAF.
    pub is_faf: bool,
    /// True if designated MAPt.
    pub is_mapt: bool,
}

impl CifpLegSummary {
    /// True when the leg is a heading/vector terminator or lacks a coordinate fix.
    #[must_use]
    pub fn is_vector_or_heading_leg(&self) -> bool {
        matches!(
            self.path_terminator.as_str(),
            "VA" | "VI" | "VM" | "VD" | "VR" | "FM"
        ) || (!self.has_coordinates && self.fix_ident.is_empty())
    }

    /// Role badge (`IAF`, `FAF`, `MAPt`, `MISSED`) joined with `·`.
    #[must_use]
    pub fn role_badge_only(&self) -> String {
        let mut parts = Vec::new();
        if self.is_iaf {
            parts.push("IAF");
        }
        if self.is_faf {
            parts.push("FAF");
        }
        if self.is_mapt {
            parts.push("MAPt");
        }
        if self.is_missed_approach {
            parts.push("MISSED");
        }
        parts.join("\u{00b7}")
    }

    /// Combined altitude, speed, and role tag label for waypoint badges.
    #[must_use]
    pub fn combined_constraint_label(&self) -> String {
        let mut parts = Vec::new();
        let alt = self.altitude_constraint.concise_label();
        if !alt.is_empty() {
            parts.push(alt);
        }
        if self.speed_limit_kt > 0 {
            parts.push(format!("{} KT", self.speed_limit_kt));
        }
        if self.is_iaf {
            parts.push("IAF".to_owned());
        }
        if self.is_faf {
            parts.push("FAF".to_owned());
        }
        if self.is_mapt {
            parts.push("MAPt".to_owned());
        }
        if self.is_missed_approach {
            parts.push("MISSED".to_owned());
        }
        parts.join(" \u{00b7} ")
    }
}

/// Airport terminal procedure summary (`Table 3` + decoded titles & transitions).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpProcedureSummary {
    /// Airport ICAO/FAA ident.
    pub airport_ident: String,
    /// Procedure coded identifier (`"PORTT4"`, `"I28R"`, etc.).
    pub procedure_ident: String,
    /// Procedure family (`0 = SID`, `1 = STAR`, `2 = Approach`).
    pub kind: u8,
    /// ARINC 424 route type byte.
    pub route_type: u8,
    /// Human-readable title (`"ILS RWY 22L"`, `"PORTT4 SID"`).
    pub human_title: String,
    /// Compact NavLog badge (`"ILS 22L"`, `"SID PORTT4"`).
    pub short_badge: String,
    /// Associated runway designator when encoded in approach ID.
    pub associated_runway_designator: Option<String>,
    /// Ordered transitions (`Table 4`).
    pub transitions: Vec<CifpTransitionSummary>,
}

/// Request payload for `CifpDatabase::assemble_procedure`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssembleProcedureRequest {
    /// Airport identifier matching `CifpProcedureSummary::airport_ident`.
    pub airport_ident: String,
    /// Procedure family (`0 = SID`, `1 = STAR`, `2 = Approach`).
    pub kind: u8,
    /// Procedure coded identifier (`"I22L"`, `"PORTT4"`).
    pub procedure_ident: String,
    /// Optional runway transition identifier.
    #[serde(default)]
    pub runway_transition_ident: Option<String>,
    /// Optional enroute or feeder transition identifier.
    #[serde(default)]
    pub enroute_or_feeder_transition_ident: Option<String>,
    /// True when Vectors-to-Final is requested.
    #[serde(default)]
    pub is_vectors_to_final: bool,
    /// Optional partial entry fix ident.
    #[serde(default)]
    pub partial_start_fix_ident: Option<String>,
    /// Optional partial exit fix ident.
    #[serde(default)]
    pub partial_exit_fix_ident: Option<String>,
    /// True to include missed approach legs.
    #[serde(default)]
    pub include_missed_approach: bool,
}

/// Output produced by `CifpDatabase::assemble_procedure`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CifpAssembledProcedure {
    /// Assembled ground-track waypoints ready for flight-plan splicing.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// All transition legs (including non-coordinate legs) for procedure previews.
    pub preview_legs: Vec<CifpLegSummary>,
    /// True if any non-missed leg uses heading/vector guidance.
    pub has_vector_legs: bool,
    /// True when VTF mode applied to an approach.
    pub is_vectors_to_final: bool,
    /// True when partial transition/slice selection omitted legs.
    pub is_partial: bool,
    /// VTF FAF identifier, if applicable.
    pub vtf_faf_ident: Option<String>,
    /// VTF FAF latitude in degrees.
    pub vtf_faf_lat_deg: Option<f64>,
    /// VTF FAF longitude in degrees.
    pub vtf_faf_lon_deg: Option<f64>,
    /// VTF inbound true course in degrees.
    pub vtf_inbound_course_true_deg: Option<f64>,
}

/// Request payload for splicing an assembled procedure into an existing waypoint list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpliceProcedureRequest {
    /// Current flight-plan waypoints.
    pub current_waypoints: Vec<FlightPlanWaypoint>,
    /// Procedure family (`0 = SID`, `1 = STAR`, `2 = Approach`).
    pub kind: u8,
    /// Airport identifier.
    pub airport_ident: String,
    /// Compact procedure badge (`"SID PORTT4"`, `"ILS 22L"`).
    pub short_badge: String,
    /// Associated landing runway hint (`"22L"`), if any.
    #[serde(default)]
    pub associated_runway_designator: Option<String>,
    /// Assembled procedure waypoints (`CifpAssembledProcedure::waypoints`).
    pub raw_legs: Vec<FlightPlanWaypoint>,
    /// Resolved airport waypoint fallback if procedure airport is missing from `current_waypoints`.
    #[serde(default)]
    pub airport_waypoint: Option<FlightPlanWaypoint>,
}

/// Spliced waypoint list and aligned destination runway produced by `splice_procedure_waypoints`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpliceProcedureResult {
    /// Updated ordered flight-plan waypoints.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Aligned destination runway designator, if matched.
    pub explicit_runway: Option<String>,
}
