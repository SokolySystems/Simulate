//! Flight plans and stored waypoints as the text of a file: plans in the flight plan format
//! planning programs exchange, waypoints in GPX.

mod xml;

#[cfg(test)]
mod tests;

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::user::LONGEST_IDENT;
use super::{FlightPlan, MAX_USER, PlanPoint};
use crate::earth::LatLon;
use crate::navdata::{NavDb, NavPoint, PointKind, ProcedureKind, UserSymbol};
use xml::{Node, written};

/// Feet in a metre.
const FEET_PER_M: f64 = 3.280_839_895;
/// A waypoint of the database is the one a file means when it is this near, nautical miles.
const SAME_NM: f64 = 1.0;

/// Why a file cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileFault {
    /// It is not of the right form.
    Unreadable,
    /// It has no waypoints.
    Empty,
    /// It names a waypoint that it does not describe, or describes one wrongly.
    BadWaypoint,
    /// It has more waypoints than a plan or the memory holds.
    TooLong,
}

impl FileFault {
    /// What the pilot is told.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Unreadable => "The file cannot be read",
            Self::Empty => "The file has no waypoints",
            Self::BadWaypoint => "The file has an invalid waypoint",
            Self::TooLong => "The file has too many waypoints",
        }
    }
}

/// The kinds of waypoint a flight plan file has, by their names there.
const KINDS: [(&str, PointKind); 6] = [
    ("AIRPORT", PointKind::Airport),
    ("VOR", PointKind::Vor),
    ("NDB", PointKind::Ndb),
    ("INT", PointKind::Fix),
    ("INT-VRP", PointKind::VisualPoint),
    (USER, PointKind::User),
];
const USER: &str = "USER WAYPOINT";

/// What a kind of waypoint is called in a file: what has no name there is a user waypoint.
fn kind_name(kind: PointKind) -> &'static str {
    let known = KINDS.iter().find(|(_, each)| *each == kind);
    known.map_or(USER, |(name, _)| name)
}

/// The flight plan in a file, and the user waypoints it brings.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct PlanFile {
    pub(super) plan: FlightPlan,
    pub(super) points: Vec<NavPoint>,
}

/// A name as this unit can write it, or nothing when none of it is left.
fn tidy(name: &str) -> Option<String> {
    let letters = name
        .trim()
        .chars()
        .map(|letter| letter.to_ascii_uppercase());
    let kept = letters.filter(|letter| letter.is_ascii_alphanumeric() || *letter == ' ');
    let name: String = kept.take(LONGEST_IDENT).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn number(text: Option<&str>) -> Result<f64, FileFault> {
    let value: f64 = text
        .and_then(|text| text.parse().ok())
        .ok_or(FileFault::BadWaypoint)?;
    value
        .is_finite()
        .then_some(value)
        .ok_or(FileFault::BadWaypoint)
}

fn place(lat: Option<&str>, lon: Option<&str>) -> Result<LatLon, FileFault> {
    let at = LatLon::new(number(lat)?, number(lon)?);
    at.is_on_earth().then_some(at).ok_or(FileFault::BadWaypoint)
}

/// A height in metres as feet, when there is one.
fn height(node: &Node, name: &str) -> Result<Option<f64>, FileFault> {
    let metres = node.value(name).map(|text| number(Some(text)));
    Ok(metres.transpose()?.map(|metres| metres * FEET_PER_M))
}

/// A waypoint of the table of a flight plan file. What the database knows of it is taken from
/// there.
fn listed(node: &Node, db: &dyn NavDb) -> Result<NavPoint, FileFault> {
    let ident = node.value("identifier").and_then(tidy);
    let ident = ident.ok_or(FileFault::BadWaypoint)?;
    let name = node.value("type").unwrap_or(USER);
    let kind = KINDS.iter().find(|(known, _)| *known == name);
    let (_, kind) = kind.ok_or(FileFault::BadWaypoint)?;
    let at = place(node.value("lat"), node.value("lon"))?;
    let known = db.named(&ident, at).into_iter();
    let known = known
        .filter(|point| point.kind == *kind && *kind != PointKind::User)
        .find(|point| point.at.distance_nm(at) <= SAME_NM);
    if let Some(known) = known {
        return Ok(known);
    }
    let mut point = NavPoint::new(ident, *kind, at);
    point.elevation_ft = height(node, "elevation")?;
    node.value("comment")
        .unwrap_or("")
        .clone_into(&mut point.name);
    Ok(point)
}

/// Reads a flight plan file.
pub(super) fn read_plan(text: &str, db: &dyn NavDb) -> Result<PlanFile, FileFault> {
    let file = xml::parse(text)?;
    if file.name != "flight-plan" {
        return Err(FileFault::Unreadable);
    }
    let table = file.child("waypoint-table").ok_or(FileFault::Empty)?;
    // Points of the table are known by what the route calls them.
    let table: Vec<(&str, &str, NavPoint)> = table
        .named("waypoint")
        .map(|node| {
            let ident = node.value("identifier").unwrap_or("");
            Ok((ident, node.value("type").unwrap_or(USER), listed(node, db)?))
        })
        .collect::<Result<_, FileFault>>()?;
    let users = table
        .iter()
        .filter(|(_, _, point)| point.kind == PointKind::User);
    let points = users.map(|(_, _, point)| point.clone()).collect();
    let mut plan = FlightPlan::default();
    if let Some(route) = file.child("route") {
        plan.name = route.value("route-name").map(ToOwned::to_owned);
        for step in route.named("route-point") {
            let ident = step.value("waypoint-identifier").unwrap_or("");
            let kind = step.value("waypoint-type");
            let found = table
                .iter()
                .find(|(known, of, _)| *known == ident && kind.is_none_or(|kind| kind == *of));
            let (_, _, point) = found.ok_or(FileFault::BadWaypoint)?;
            plan.points.push(PlanPoint::new(point.clone()));
        }
    }
    if table.is_empty() || plan.points.is_empty() {
        return Err(FileFault::Empty);
    }
    plan.checked().map_err(|_| FileFault::TooLong)?;
    Ok(PlanFile { plan, points })
}

/// Writes a flight plan file. The format has no terminal procedures: they are left out, and
/// the airport an approach stood in the place of is put back.
pub(super) fn write_plan(plan: &FlightPlan) -> String {
    let mut plan = plan.clone();
    for kind in [
        ProcedureKind::Approach,
        ProcedureKind::Arrival,
        ProcedureKind::Departure,
    ] {
        plan.remove_procedure(kind);
    }
    let points: Vec<&NavPoint> = plan.points.iter().map(|p| &p.point).collect();
    let mut table: Vec<&NavPoint> = Vec::new();
    for point in &points {
        let same = |known: &&NavPoint| known.ident == point.ident && known.kind == point.kind;
        if !table.iter().any(same) {
            table.push(point);
        }
    }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<flight-plan>\n");
    out.push_str("  <waypoint-table>\n");
    for point in table {
        out.push_str(&format!(
            "    <waypoint>\n      <identifier>{}</identifier>\n      <type>{}</type>\n      \
             <country-code/>\n      <lat>{:.6}</lat>\n      <lon>{:.6}</lon>\n      \
             <comment>{}</comment>\n",
            written(&point.ident),
            kind_name(point.kind),
            point.at.lat_deg,
            point.at.lon_deg,
            written(&point.name),
        ));
        if let Some(ft) = point.elevation_ft {
            let metres = ft / FEET_PER_M;
            out.push_str(&format!("      <elevation>{metres:.1}</elevation>\n"));
        }
        out.push_str("    </waypoint>\n");
    }
    out.push_str(&format!(
        "  </waypoint-table>\n  <route>\n    <route-name>{}</route-name>\n    \
         <flight-plan-index>1</flight-plan-index>\n",
        written(&plan.title())
    ));
    for point in points {
        out.push_str(&format!(
            "    <route-point>\n      <waypoint-identifier>{}</waypoint-identifier>\n      \
             <waypoint-type>{}</waypoint-type>\n      <waypoint-country-code/>\n    \
             </route-point>\n",
            written(&point.ident),
            kind_name(point.kind),
        ));
    }
    out.push_str("  </route>\n</flight-plan>\n");
    out
}

/// The symbols of user waypoints by the words other programs name them with.
const SYMBOLS: [(&str, UserSymbol); 9] = [
    ("heliport", UserSymbol::Heliport),
    ("airport", UserSymbol::Airport),
    ("flag", UserSymbol::Flag),
    ("fuel", UserSymbol::Fuel),
    ("gas station", UserSymbol::Fuel),
    ("tower", UserSymbol::Tower),
    ("town", UserSymbol::Town),
    ("city", UserSymbol::Town),
    ("residence", UserSymbol::Town),
];

/// Reads the waypoints of a GPX file. One without a name has an empty identifier.
pub(super) fn read_points(text: &str) -> Result<Vec<NavPoint>, FileFault> {
    let file = xml::parse(text)?;
    if file.name != "gpx" {
        return Err(FileFault::Unreadable);
    }
    let points: Vec<NavPoint> = file
        .named("wpt")
        .map(|node| {
            let at = place(node.attribute("lat"), node.attribute("lon"))?;
            let ident = node.value("name").and_then(tidy).unwrap_or_default();
            let mut point = NavPoint::new(ident, PointKind::User, at);
            point.elevation_ft = height(node, "ele")?;
            node.value("cmt").unwrap_or("").clone_into(&mut point.name);
            let symbol = node.value("sym").unwrap_or("").to_lowercase();
            let known = SYMBOLS.iter().find(|(word, _)| symbol.contains(word));
            point.symbol = known.map_or(UserSymbol::Waypoint, |(_, symbol)| *symbol);
            Ok(point)
        })
        .collect::<Result<_, FileFault>>()?;
    match points.len() {
        0 => Err(FileFault::Empty),
        count if count > MAX_USER => Err(FileFault::TooLong),
        _ => Ok(points),
    }
}

/// Writes the waypoints in memory to a GPX file.
pub(super) fn write_points(points: &[NavPoint]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <gpx version=\"1.1\" creator=\"Flight display\" \
         xmlns=\"http://www.topografix.com/GPX/1/1\">\n",
    );
    for point in points {
        let (lat, lon) = (point.at.lat_deg, point.at.lon_deg);
        out.push_str(&format!("  <wpt lat=\"{lat:.6}\" lon=\"{lon:.6}\">\n"));
        if let Some(ft) = point.elevation_ft {
            out.push_str(&format!("    <ele>{:.1}</ele>\n", ft / FEET_PER_M));
        }
        out.push_str(&format!(
            "    <name>{}</name>\n    <cmt>{}</cmt>\n    <sym>{}</sym>\n  </wpt>\n",
            written(&point.ident),
            written(&point.name),
            point.symbol.name(),
        ));
    }
    out.push_str("</gpx>\n");
    out
}
