//! Canonical flight-plan domain models shared across `FlightDeckKit`, FFI, and Web EFB.

use great_circle::LatLon;
use serde::{Deserialize, Serialize};

pub use super::airway_leg::AirwayLeg;
pub use super::unread_text::{
    UnreadRoutePart, UnreadRouteText, UnreadRouteWord, UnresolvedRoutePart,
};

/// Navigation point classification across Earth (`FAA NASR` / `ICAO`) and off-world reference bodies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WaypointKind {
    /// Airport (`apt`).
    #[serde(rename = "airport")]
    Airport,
    /// VORTAC navaid.
    #[serde(rename = "vortac")]
    Vortac,
    /// VOR/DME navaid.
    #[serde(rename = "vor_dme")]
    VorDme,
    /// VOR navaid.
    #[serde(rename = "vor")]
    Vor,
    /// TACAN navaid.
    #[serde(rename = "tacan")]
    Tacan,
    /// NDB navaid.
    #[serde(rename = "ndb")]
    Ndb,
    /// Enroute / terminal fix.
    #[default]
    #[serde(rename = "fix")]
    Fix,
    /// VFR reporting point.
    #[serde(rename = "vfr")]
    VfrWaypoint,
    /// Lat/lon or PBD coordinate waypoint.
    #[serde(rename = "coordinate")]
    Coordinate,
    /// Off-world planetary landing site.
    #[serde(rename = "site")]
    PlanetarySite,
}

impl WaypointKind {
    /// ForeFlight-aligned type label for search & NavLog rows (`""` for airports).
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Airport => "",
            Self::Vortac => "VORTAC",
            Self::VorDme => "VOR/DME",
            Self::Vor => "VOR",
            Self::Tacan => "TACAN",
            Self::Ndb => "NDB",
            Self::Fix => "FIX",
            Self::VfrWaypoint => "VP",
            Self::Coordinate => "GPS",
            Self::PlanetarySite => "SITE",
        }
    }
}

/// Structured waypoint altitude constraint matching Swift `WaypointAltitudeConstraint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WaypointAltitudeConstraint {
    /// No altitude constraint assigned.
    #[default]
    None,
    /// Exact crossing altitude in feet.
    At {
        /// Constraint altitude in feet MSL/FL.
        feet: i32,
    },
    /// At-or-above crossing floor in feet.
    AtOrAbove {
        /// Minimum altitude in feet.
        feet: i32,
    },
    /// At-or-below crossing ceiling in feet.
    AtOrBelow {
        /// Maximum altitude in feet.
        feet: i32,
    },
    /// Vertical window `[lower_feet, upper_feet]`.
    #[serde(rename_all = "camelCase")]
    Between {
        /// Lower bound in feet.
        lower_feet: i32,
        /// Upper bound in feet.
        upper_feet: i32,
    },
}

impl WaypointAltitudeConstraint {
    /// True when any constraint is assigned.
    #[must_use]
    pub const fn is_assigned(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Formats `@2000'`, `≥2000'`, `≤3000'`, `2000'-4000'`, or `FL180`.
    #[must_use]
    pub fn concise_label(self) -> String {
        match self {
            Self::None => String::new(),
            Self::At { feet } => format!("@{}", format_display_alt(feet)),
            Self::AtOrAbove { feet } => format!("\u{2265}{}", format_display_alt(feet)),
            Self::AtOrBelow { feet } => format!("\u{2264}{}", format_display_alt(feet)),
            Self::Between {
                lower_feet,
                upper_feet,
            } => format!(
                "{}-{}",
                format_display_alt(lower_feet),
                format_display_alt(upper_feet)
            ),
        }
    }
}

fn format_display_alt(feet: i32) -> String {
    if feet >= 18_000 && feet % 100 == 0 {
        format!("FL{}", feet / 100)
    } else {
        format!("{feet}'")
    }
}

/// ARINC 424 waypoint sequencing turn geometry (`Fly-By` vs. `Fly-Over`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaypointTurnType {
    /// Lead-turn fly-by.
    #[default]
    #[serde(rename = "Fly-By")]
    FlyBy,
    /// Mandatory station passage (`◎`).
    #[serde(rename = "Fly-Over")]
    FlyOver,
}

/// Pilot-specified forced turn direction out of a flight-plan fix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaypointTurnDirection {
    /// Unconstrained shortest turn.
    #[default]
    #[serde(rename = "Auto")]
    Auto,
    /// Left turn.
    #[serde(rename = "Left")]
    Left,
    /// Right turn.
    #[serde(rename = "Right")]
    Right,
}

/// Active CIFP terminal procedure loaded into the route (`kind`: `0 = SID`, `1 = STAR`, `2 = Approach`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedProcedureSelection {
    /// Procedure family (`0 = SID`, `1 = STAR`, `2 = Approach`).
    pub kind: u8,
    /// Airport ICAO/FAA identifier.
    pub airport_ident: String,
    /// Procedure coded identifier (`PORTT4`, `I28R`, etc.).
    pub procedure_ident: String,
    /// Human-readable procedure title.
    pub human_title: String,
    /// Compact pill badge label.
    pub short_badge: String,
    /// Selected runway transition identifier, if any.
    #[serde(default)]
    pub runway_transition_ident: Option<String>,
    /// Selected enroute or feeder transition identifier, if any.
    #[serde(default)]
    pub enroute_or_feeder_transition_ident: Option<String>,
    /// True when Vectors-to-Final mode is active.
    #[serde(default)]
    pub is_vectors_to_final: bool,
    /// Partial procedure entry fix ident.
    #[serde(default)]
    pub partial_start_fix_ident: Option<String>,
    /// Partial procedure exit fix ident.
    #[serde(default)]
    pub partial_exit_fix_ident: Option<String>,
    /// True when missed approach legs are included.
    #[serde(default)]
    pub include_missed_approach: bool,
    /// True when partial procedure trim was applied.
    #[serde(default)]
    pub is_partial: bool,
    /// True when procedure contains heading/vector legs.
    #[serde(default)]
    pub has_vector_legs: bool,
    /// VTF final approach fix ident.
    #[serde(default)]
    pub vtf_faf_ident: Option<String>,
    /// VTF final approach fix latitude in degrees.
    #[serde(default)]
    pub vtf_faf_lat_deg: Option<f64>,
    /// VTF final approach fix longitude in degrees.
    #[serde(default)]
    pub vtf_faf_lon_deg: Option<f64>,
    /// VTF inbound true course in degrees.
    #[serde(default)]
    pub vtf_inbound_course_true_deg: Option<f64>,
}

/// Ordered waypoint in the flight plan state (`FlightPlanState`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightPlanWaypoint {
    /// Stable UUID string preserving identity across edits.
    pub id: String,
    /// Source database point key (`apt:KEWR`, `fix:SBJ`, etc.).
    pub point_key: String,
    /// Display & nav identifier.
    pub ident: String,
    /// Waypoint category.
    pub kind: WaypointKind,
    /// Descriptive facility/waypoint name.
    pub name: String,
    /// Region / state code.
    #[serde(default)]
    pub region: String,
    /// WGS-84 latitude in degrees.
    pub latitude_deg: f64,
    /// WGS-84 longitude in degrees.
    pub longitude_deg: f64,
    /// Datum elevation in metres.
    #[serde(default)]
    pub altitude_datum_m: f64,
    /// Available runway designators (populated for airports).
    #[serde(default)]
    pub runways: Vec<String>,
    /// Optional airway or CIFP procedure tag.
    #[serde(default)]
    pub airway_or_procedure_tag: String,
    /// Optional altitude & fix role display tag.
    #[serde(default)]
    pub altitude_constraint_tag: String,
    /// Structured pilot or CIFP altitude constraint.
    #[serde(default)]
    pub altitude_constraint: WaypointAltitudeConstraint,
    /// Fly-by vs. fly-over behavior.
    #[serde(default)]
    pub turn_type: WaypointTurnType,
    /// Optional forced turn direction.
    #[serde(default)]
    pub turn_direction: WaypointTurnDirection,
    /// Concise procedure fix role (`IAF`, `FAF`, `MAPt`, `VTF`).
    #[serde(default)]
    pub procedure_role_tag: String,
    /// True when leg is part of the missed approach beyond destination.
    #[serde(default)]
    pub is_missed_approach: bool,
    /// Canonical ICAO definition preserved verbatim (e.g. `"JFK180020"`, `"JFK180/DPK270"`, `"4030N07415W"`, `"40N074W"`).
    #[serde(default)]
    pub icao_definition: Option<String>,
    /// Optional ICAO speed/level change token (e.g. `"N0150A095"`, `"M082F350"`, `"C/M082F290F350"`).
    #[serde(default)]
    pub speed_level_change: Option<String>,
    /// Optional ICAO route modifier token (e.g. `"DCT"`, `"VFR"`, `"IFR"`, `"STAY1/0030"`).
    #[serde(default)]
    pub route_modifier: Option<String>,
    /// Time the pilot wants to cross this point, in seconds since the Unix epoch.
    #[serde(default)]
    pub tot_utc_s: Option<i64>,
    /// The route has this point of its own, and a departure or an arrival joins it here. The point
    /// stays when the procedure goes.
    #[serde(default)]
    pub joins_procedure: bool,
    /// The airway that leads here from the point before.
    #[serde(default)]
    pub airway_leg: Option<AirwayLeg>,
}

impl FlightPlanWaypoint {
    /// Where the point is.
    #[must_use]
    pub const fn position(&self) -> LatLon {
        LatLon::new(self.latitude_deg, self.longitude_deg)
    }

    /// Effective altitude/role display tag (`@2000' · FAF`, tag fallback, or role tag).
    #[must_use]
    pub fn effective_altitude_display_tag(&self) -> String {
        let label = self.altitude_constraint.concise_label();
        if !label.is_empty() {
            return if self.procedure_role_tag.is_empty() {
                label
            } else {
                format!("{label} \u{00b7} {}", self.procedure_role_tag)
            };
        }
        if !self.altitude_constraint_tag.is_empty() {
            return self.altitude_constraint_tag.clone();
        }
        self.procedure_role_tag.clone()
    }
}

/// Complete reversible snapshot for atomic route Undo / Redo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightPlanUndoSnapshot {
    /// Route waypoints at snapshot capture.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Active leg TO index.
    pub active_waypoint_index: usize,
    /// Selected destination runway.
    #[serde(default)]
    pub destination_runway: Option<String>,
    /// Active departure procedure selection.
    #[serde(default)]
    pub active_departure_procedure: Option<LoadedProcedureSelection>,
    /// Active arrival procedure selection.
    #[serde(default)]
    pub active_arrival_procedure: Option<LoadedProcedureSelection>,
    /// Active approach procedure selection.
    #[serde(default)]
    pub active_approach_procedure: Option<LoadedProcedureSelection>,
    /// Parts of the route text without a point.
    #[serde(default)]
    pub unread: UnreadRouteText,
}

/// Active published or pilot-entered holding pattern overlaid on the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveHoldPattern {
    /// Holding fix waypoint UUID, if linked to a route waypoint.
    pub fix_id: String,
    /// Holding fix identifier displayed on labels.
    pub fix_ident: String,
    /// Holding fix WGS-84 latitude in degrees.
    pub latitude_deg: f64,
    /// Holding fix WGS-84 longitude in degrees.
    pub longitude_deg: f64,
    /// Inbound true course to the holding fix in degrees (`[0, 360)`).
    pub inbound_course_true_deg: f64,
    /// Straight inbound/outbound leg length in nautical miles.
    pub leg_length_nm: f64,
    /// True for standard right-hand turns, false for left-hand turns.
    pub right_turns: bool,
}

/// Canonical flight-plan state enforcing active-leg invariants and monotonic `route_revision`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightPlanState {
    /// Ordered route waypoints.
    pub waypoints: Vec<FlightPlanWaypoint>,
    /// Index of the active TO waypoint.
    pub active_waypoint_index: usize,
    /// Selected destination runway identifier.
    #[serde(default)]
    pub destination_runway: Option<String>,
    /// Active SID selection.
    #[serde(default)]
    pub active_departure_procedure: Option<LoadedProcedureSelection>,
    /// Active STAR selection.
    #[serde(default)]
    pub active_arrival_procedure: Option<LoadedProcedureSelection>,
    /// Active IAP selection.
    #[serde(default)]
    pub active_approach_procedure: Option<LoadedProcedureSelection>,
    /// Synthetic origin waypoint during single-target Direct-To.
    #[serde(default)]
    pub direct_to_origin: Option<FlightPlanWaypoint>,
    /// Optional inbound true course (`[0, 360)`) for Direct-To intercept ray guidance.
    #[serde(default)]
    pub direct_to_intercept_deg: Option<f64>,
    /// True when automatic waypoint sequencing is suspended.
    #[serde(default)]
    pub sequencing_suspended: bool,
    /// Active racetrack holding pattern guidance overlay, if any.
    #[serde(default)]
    pub active_hold: Option<ActiveHoldPattern>,
    /// Lateral parallel offset in nautical miles (`-20.0..=20.0`; `0.0` = off).
    #[serde(default)]
    pub parallel_offset_nm: f64,
    /// Parts of the route text without a point.
    #[serde(default)]
    pub unread: UnreadRouteText,
    /// Monotonic edit revision incremented on structural or visible changes.
    pub route_revision: u64,
    /// Planetary body mean render radius in metres.
    pub body_radius_meters: f64,
}

pub use super::actions::{FlightPlanAction, FlightPlanReduceResult};
