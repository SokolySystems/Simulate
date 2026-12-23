//! What the avionics ask of a navigation database.
//!
//! The database belongs to the host: the avionics hold only the points of the flight
//! plan, copied out of it, so a plan stays flyable when the database changes under it.

mod chart;
mod facts;

use alloc::string::String;
use alloc::vec::Vec;
pub use facts::{
    AirportCriteria, RunwayLights, RunwaySurface, Site, Usage, UserSymbol, WantedSurface,
};
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;

pub use chart::{
    AirportMark, AirportSize, AirwayLeg, AirwayLevel, NavaidKind, NavaidMark, Surface,
};

/// What kind of point a waypoint is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointKind {
    /// An airport.
    Airport,
    /// A VHF omnidirectional range, with or without distance measuring.
    Vor,
    /// A non-directional beacon.
    Ndb,
    /// A named intersection or area navigation fix.
    Fix,
    /// A visual reporting point.
    VisualPoint,
    /// A waypoint the pilot stored.
    User,
    /// A runway threshold.
    Runway,
    /// A city.
    City,
    /// An en route control centre's radio site; its frequency is the centre's.
    Centre,
    /// A flight service station's radio site.
    FlightService,
}

/// A point the database knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavPoint {
    /// The identifier.
    pub ident: String,
    /// The name, empty when it has none beyond the identifier.
    pub name: String,
    /// The region: state or country.
    pub region: String,
    /// What it is.
    pub kind: PointKind,
    /// Where it is.
    pub at: LatLon,
    /// Elevation above mean sea level, feet, where the database has one.
    pub elevation_ft: Option<f64>,
    /// The frequency of a navaid or a radio site, kilohertz.
    pub khz: Option<u32>,
    /// The longest runway of an airport, feet.
    pub longest_runway_ft: Option<f64>,
    /// An airport with a control tower.
    pub towered: bool,
    /// The symbol the pilot gave a stored waypoint.
    pub symbol: UserSymbol,
}

impl NavPoint {
    /// A place of which nothing but its identifier is known.
    #[must_use]
    pub const fn new(ident: String, kind: PointKind, at: LatLon) -> Self {
        Self {
            ident,
            name: String::new(),
            region: String::new(),
            kind,
            at,
            elevation_ft: None,
            khz: None,
            longest_runway_ft: None,
            towered: false,
            symbol: UserSymbol::Waypoint,
        }
    }
}

/// What a frequency of an airport is for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AirportFrequency {
    /// The service: `Tower`, `Ground`, `ATIS` and so on.
    pub service: String,
    /// The frequency, kilohertz.
    pub khz: u32,
    /// The service can only be received, as a weather broadcast is.
    pub receive_only: bool,
    /// The service works for part of the day.
    pub part_time: bool,
    /// What else is published: its call sign, its sector, its hours, remarks.
    pub notes: Vec<String>,
}

/// One end of a runway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunwayEnd {
    /// The designator, `09L`.
    pub ident: String,
    /// The landing threshold.
    pub threshold: LatLon,
    /// True landing course, degrees.
    pub course_deg: f64,
    /// Threshold elevation above mean sea level, feet.
    pub elevation_ft: f64,
    /// Published visual or instrument glide path angle, degrees, where there is one.
    pub glidepath_deg: Option<f64>,
    /// Displaced threshold, feet.
    pub displaced_ft: f64,
}

/// A runway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Runway {
    /// Length, feet.
    pub length_ft: f64,
    /// Width, feet.
    pub width_ft: f64,
    /// What it is made of.
    pub surface: RunwaySurface,
    /// Its edge lights.
    pub lights: RunwayLights,
    /// The two ends.
    pub ends: [RunwayEnd; 2],
}

/// Everything the database has on an airport.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Airport {
    /// The airport as a point.
    pub point: NavPoint,
    /// The city it serves.
    pub city: String,
    /// Who may use it.
    pub usage: Usage,
    /// What lands there.
    pub site: Site,
    /// Whether fuel is sold there, where the database says.
    pub fuel: Option<bool>,
    /// Its runways, longest first.
    pub runways: Vec<Runway>,
    /// Its frequencies.
    pub frequencies: Vec<AirportFrequency>,
}

/// What a terminal procedure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcedureKind {
    /// A standard instrument departure.
    Departure,
    /// A standard terminal arrival.
    Arrival,
    /// An instrument approach.
    Approach,
}

/// The guidance the final segment of an approach gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApproachGuidance {
    /// Lateral satellite guidance only.
    Lnav,
    /// Lateral satellite guidance with an advisory glidepath.
    LnavPlusV,
    /// Satellite guidance with an approved barometric or augmented glidepath.
    LnavVnav,
    /// Localizer performance with vertical guidance.
    Lpv,
    /// An instrument landing system.
    Ils,
    /// A localizer without a glideslope.
    Localizer,
    /// A VHF omnidirectional range.
    Vor,
    /// A non-directional beacon.
    Ndb,
    /// No instrument guidance: a visual or unclassified procedure.
    Visual,
}

impl ApproachGuidance {
    /// It is published with vertical satellite guidance.
    #[must_use]
    pub const fn has_glidepath(self) -> bool {
        matches!(self, Self::Lpv | Self::LnavVnav | Self::LnavPlusV)
    }
}

/// A procedure in the database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureHead {
    /// The database's own name for it, unique at its airport.
    pub key: String,
    /// What a pilot calls it: `ILS 04R`.
    pub title: String,
    /// What it is.
    pub kind: ProcedureKind,
    /// The runway it serves, if one.
    pub runway: Option<String>,
    /// The guidance of an approach's final segment.
    pub guidance: ApproachGuidance,
    /// Its transitions, by name.
    pub transitions: Vec<String>,
}

/// An altitude a procedure or the pilot puts on a waypoint, feet above mean sea level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AltitudeLimit {
    /// Cross at the altitude.
    At(f64),
    /// Cross at the altitude or above.
    AtOrAbove(f64),
    /// Cross at the altitude or below.
    AtOrBelow(f64),
    /// Cross between two altitudes, the lower first.
    Between(f64, f64),
}

/// What a fix of a procedure is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FixRole {
    /// No particular role.
    #[default]
    Enroute,
    /// Initial approach fix.
    Initial,
    /// Final approach fix.
    Final,
    /// Missed approach point.
    MissedApproachPoint,
    /// Part of the missed approach.
    Missed,
}

/// One flyable leg of a procedure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureFix {
    /// The point the leg ends at.
    pub point: NavPoint,
    /// Its altitude limit.
    pub limit: Option<AltitudeLimit>,
    /// What it is for.
    pub role: FixRole,
}

/// The class of an airspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirspaceClass {
    /// Class B or a terminal manoeuvring area.
    B,
    /// Class C or a terminal control area.
    C,
    /// Class D.
    D,
    /// A restricted area.
    Restricted,
    /// A prohibited area.
    Prohibited,
    /// A warning area, over international waters.
    Warning,
    /// An alert area.
    Alert,
    /// A military operations area.
    Military,
    /// Any other, including identification zones.
    Other,
    /// An airway that is controlled airspace, as in Europe.
    EuroAirway,
}

/// An airspace near the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Airspace {
    /// Its name.
    pub name: String,
    /// Its class.
    pub class: AirspaceClass,
    /// Floor above mean sea level, feet.
    pub floor_ft: f64,
    /// Ceiling above mean sea level, feet.
    pub ceiling_ft: f64,
    /// Its outline.
    pub outline: Vec<LatLon>,
    /// Who controls it, where the database says.
    pub agency: Option<String>,
}

/// An obstacle on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    /// Where it stands.
    pub at: LatLon,
    /// Height of its top above mean sea level, feet.
    pub top_msl_ft: f64,
    /// Its height above the ground, feet.
    pub height_ft: f64,
    /// It is lighted.
    pub lighted: bool,
}

/// Which database is loaded and when it is current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Edition {
    /// What the database covers.
    pub coverage: String,
    /// Its cycle, `2611`.
    pub cycle: String,
    /// First day it is effective, `29-OCT-2026`.
    pub effective: String,
    /// Day it expires.
    pub expires: String,
    /// The moment it does, seconds since 1970.
    pub expires_utc_s: Option<i64>,
}

impl Edition {
    /// Whether it is out of date at `utc_s`.
    #[must_use]
    pub fn expired(&self, utc_s: f64) -> bool {
        self.expires_utc_s
            .is_some_and(|expires| utc_s >= expires as f64)
    }
}

/// One of the databases a display flies with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Database {
    /// Airports, navaids, airspaces and procedures.
    Navigation,
    /// Heights of the ground.
    Terrain,
    /// Obstacles.
    Obstacle,
}

impl Database {
    /// What it is called in a message.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Navigation => "navigation",
            Self::Terrain => "terrain",
            Self::Obstacle => "obstacle",
        }
    }
}

/// Airports looked at for those a pilot's criteria admit.
pub const AIRPORTS_JUDGED: usize = 400;

/// A navigation database.
pub trait NavDb {
    /// The database's editions, one row per kind of data.
    fn editions(&self) -> Vec<Edition>;
    /// The databases that are not installed; none by default.
    fn missing(&self) -> Vec<Database> {
        Vec::new()
    }
    /// The airport `ident`.
    fn airport(&self, ident: &str) -> Option<Airport>;
    /// The points called exactly `ident`, nearest to `near` first.
    fn named(&self, ident: &str, near: LatLon) -> Vec<NavPoint>;
    /// Up to `limit` points whose identifier starts with `prefix`, nearest first.
    fn starting_with(&self, prefix: &str, near: LatLon, limit: usize) -> Vec<NavPoint>;
    /// Up to `limit` points whose name or city contains `text`, nearest first.
    fn searching(&self, text: &str, city: bool, near: LatLon, limit: usize) -> Vec<NavPoint>;
    /// Up to `limit` points of `kind`, nearest first.
    fn nearest(&self, kind: PointKind, near: LatLon, limit: usize) -> Vec<NavPoint>;
    /// Up to `limit` of the airports that `criteria` admit, nearest first.
    fn nearest_airports(
        &self,
        near: LatLon,
        criteria: &AirportCriteria,
        limit: usize,
    ) -> Vec<Airport> {
        let points = self.nearest(PointKind::Airport, near, AIRPORTS_JUDGED);
        let airports = points.iter().filter_map(|point| self.airport(&point.ident));
        let admitted = airports.filter(|airport| criteria.admit(airport));
        admitted.take(limit).collect()
    }
    /// The points of `kinds` between the south-west and north-east corners, the more
    /// important first, up to `limit`.
    fn within(&self, corners: [LatLon; 2], kinds: &[PointKind], limit: usize) -> Vec<NavPoint>;
    /// The airports between the south-west and north-east corners as a chart marks them,
    /// heliports and seaplane bases among them, the more important first, up to `limit`.
    fn airport_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<AirportMark> {
        let points = self.within(corners, &[PointKind::Airport], limit);
        let airports = points.iter().filter_map(|point| self.airport(&point.ident));
        airports
            .map(|airport| {
                let procedures = self.procedures(&airport.point.ident);
                let mut kinds = procedures.iter().map(|procedure| procedure.kind);
                AirportMark::of(&airport, kinds.any(|kind| kind == ProcedureKind::Approach))
            })
            .collect()
    }
    /// The navaids between two corners as a chart marks them, the more important first, up
    /// to `limit`.
    fn navaid_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<NavaidMark> {
        let points = self.within(corners, &[PointKind::Vor, PointKind::Ndb], limit);
        points.into_iter().map(NavaidMark::of).collect()
    }
    /// The procedures of the airport `ident`.
    fn procedures(&self, ident: &str) -> Vec<ProcedureHead>;
    /// The fixes of the procedure `key` at `ident` flown from `transition`; without one,
    /// from vectors to its final course.
    fn procedure(&self, ident: &str, key: &str, transition: Option<&str>) -> Vec<ProcedureFix>;
    /// Every point of the airway `route` that passes `through`, in order along it.
    fn airway_through(&self, route: &str, through: &str) -> Vec<NavPoint>;
    /// The legs of the airways of `level` with an end within `radius_nm` of a place, up to
    /// `limit`.
    fn airway_legs(
        &self,
        near: LatLon,
        radius_nm: f64,
        level: AirwayLevel,
        limit: usize,
    ) -> Vec<AirwayLeg>;
    /// The points of the airway `route` from `from` to `to`, both included.
    fn airway(&self, route: &str, from: &str, to: &str) -> Vec<NavPoint>;
    /// The airspaces within `radius_nm` of a place.
    fn airspaces(&self, near: LatLon, radius_nm: f64) -> Vec<Airspace>;
    /// The obstacles within `radius_nm` of a place.
    fn obstacles(&self, near: LatLon, radius_nm: f64) -> Vec<Obstacle>;
    /// Terrain height above mean sea level, feet, where the database has it.
    fn terrain_ft(&self, at: LatLon) -> Option<f64>;
    /// Magnetic variation, degrees, east positive.
    fn variation_deg(&self, at: LatLon) -> f64;
}

/// A database with nothing in it.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyNavDb;

impl NavDb for EmptyNavDb {
    fn editions(&self) -> Vec<Edition> {
        Vec::new()
    }
    fn missing(&self) -> Vec<Database> {
        use Database::{Navigation, Obstacle, Terrain};
        [Navigation, Terrain, Obstacle].to_vec()
    }
    fn airport(&self, _ident: &str) -> Option<Airport> {
        None
    }
    fn named(&self, _ident: &str, _near: LatLon) -> Vec<NavPoint> {
        Vec::new()
    }
    fn starting_with(&self, _prefix: &str, _near: LatLon, _limit: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn searching(&self, _text: &str, _city: bool, _near: LatLon, _limit: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn nearest(&self, _kind: PointKind, _near: LatLon, _limit: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn within(&self, _corners: [LatLon; 2], _kinds: &[PointKind], _limit: usize) -> Vec<NavPoint> {
        Vec::new()
    }
    fn procedures(&self, _ident: &str) -> Vec<ProcedureHead> {
        Vec::new()
    }
    fn procedure(&self, _: &str, _: &str, _: Option<&str>) -> Vec<ProcedureFix> {
        Vec::new()
    }
    fn airway_through(&self, _route: &str, _through: &str) -> Vec<NavPoint> {
        Vec::new()
    }
    fn airway_legs(&self, _: LatLon, _: f64, _: AirwayLevel, _: usize) -> Vec<AirwayLeg> {
        Vec::new()
    }
    fn airway(&self, _route: &str, _from: &str, _to: &str) -> Vec<NavPoint> {
        Vec::new()
    }
    fn airspaces(&self, _near: LatLon, _radius_nm: f64) -> Vec<Airspace> {
        Vec::new()
    }
    fn obstacles(&self, _near: LatLon, _radius_nm: f64) -> Vec<Obstacle> {
        Vec::new()
    }
    fn terrain_ft(&self, _at: LatLon) -> Option<f64> {
        None
    }
    fn variation_deg(&self, _at: LatLon) -> f64 {
        0.0
    }
}
