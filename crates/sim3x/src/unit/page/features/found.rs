//! What lies at a place of the map.

use sim_glass::{MapProjection, Point};

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    Airspace, AirspaceClass, AirwayLeg, AirwayLevel, NavPoint, Obstacle, PointKind,
};
use sim3x_avionics::sensed::{Advisory, AdvisoryKind, Metar};
use sim3x_avionics::suite::hazards::TrafficTrack;

use super::super::super::View;
use super::super::super::act::{Page, Told};
use super::super::super::style::distance;

/// How far from the pointer a symbol still counts as touched, pixels.
const REACH_PX: f32 = 20.0;
/// How far a line does.
const LINE_PX: f32 = 10.0;

/// Something on the map.
#[derive(Debug, Clone, Copy)]
pub(super) enum Feature<'a> {
    Point(&'a NavPoint),
    Traffic(&'a TrafficTrack),
    Weather(&'a Metar),
    Advisory(&'a Advisory),
    Obstacle(&'a Obstacle),
    Airway(&'a AirwayLeg),
    Airspace(&'a Airspace),
}

/// Whether `at` lies inside `outline`.
pub(crate) fn inside(outline: &[LatLon], at: LatLon) -> bool {
    let next = outline.iter().cycle().skip(1);
    outline.iter().zip(next).fold(false, |inside, (a, b)| {
        let spans = (a.lat_deg > at.lat_deg) != (b.lat_deg > at.lat_deg);
        let part = (at.lat_deg - a.lat_deg) / (b.lat_deg - a.lat_deg);
        let crosses = spans && at.lon_deg < a.lon_deg + part * (b.lon_deg - a.lon_deg);
        inside != crosses
    })
}

/// How far `at` is from the line between `ends`.
fn from_line(at: Point, [a, b]: [Point; 2]) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.mul_add(dx, dy * dy).max(f32::EPSILON);
    let along = ((at.x - a.x) * dx + (at.y - a.y) * dy) / length;
    let part = along.clamp(0.0, 1.0);
    (a.x + part * dx - at.x).hypot(a.y + part * dy - at.y)
}

/// Everything at the place `at`, the nearest first.
pub(super) fn found<'a>(view: &View<'a>, map: &MapProjection, at: LatLon) -> Vec<Feature<'a>> {
    let suite = view.suite;
    let around = &view.cache.around;
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    let pointer = place(at);
    let apart = |at: LatLon| {
        let place = place(at);
        (place.x - pointer.x).hypot(place.y - pointer.y)
    };
    let close = |at: LatLon| apart(at) < REACH_PX;
    // The map can be set to leave these out; the other pages always draw their own.
    let layers = &suite.settings.map.layers;
    let drawn = |layer: bool| layer || view.state.page != Page::Map;
    let traffic = suite.hazards.traffic.iter();
    let traffic = traffic.filter(|track| drawn(layers.traffic) && close(track.traffic.at));
    let mut found: Vec<Feature<'_>> = traffic.map(Feature::Traffic).collect();
    found.extend(points(view, apart));
    let weather = suite.sensed.weather.as_ref();
    if let Some(weather) = weather.filter(|_| drawn(layers.weather)) {
        let metars = weather.metars.iter().filter(|metar| close(metar.at));
        found.extend(metars.map(Feature::Weather));
    }
    let obstacles = around.obstacles.iter().filter(|o| close(o.at));
    found.extend(obstacles.map(Feature::Obstacle));
    let airways = around.airways.iter();
    let airways = airways.filter(|_| view.state.page != Page::Weather);
    let on_airway = |leg: &&AirwayLeg| {
        let ends = leg.ends.each_ref().map(|end| place(end.at));
        from_line(pointer, ends) < LINE_PX
    };
    found.extend(airways.filter(on_airway).map(Feature::Airway));
    if let Some(weather) = weather.filter(|_| drawn(layers.weather)) {
        let over = weather.advisories.iter().filter(|a| inside(&a.outline, at));
        found.extend(over.map(Feature::Advisory));
    }
    let spaces = around.airspaces.iter().filter(|s| inside(&s.outline, at));
    found.extend(spaces.map(Feature::Airspace));
    found
}

/// The points at the pointer, the nearest first and each once.
fn points<'a>(view: &View<'a>, apart: impl Fn(LatLon) -> f32) -> Vec<Feature<'a>> {
    let fms = &view.suite.fms;
    let points = fms.plan.points.iter().map(|planned| &planned.point);
    let points = points
        .chain(view.cache.around.points_shown())
        .chain(&fms.user_points);
    let mut near: Vec<(&NavPoint, f32)> = points
        .map(|point| (point, apart(point.at)))
        .filter(|(_, px)| *px < REACH_PX)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut found: Vec<&NavPoint> = Vec::new();
    for (point, _) in near {
        if !found.iter().any(|other| other.ident == point.ident) {
            found.push(point);
        }
    }
    found.into_iter().map(Feature::Point).collect()
}

const fn point_kind(kind: PointKind) -> &'static str {
    match kind {
        PointKind::Airport => "Airport",
        PointKind::Runway => "Runway",
        PointKind::Vor => "VOR",
        PointKind::Ndb => "NDB",
        PointKind::Fix => "Intersection",
        PointKind::VisualPoint => "VRP",
        PointKind::User => "User Waypoint",
        PointKind::City => "City",
        PointKind::Centre => "ATC",
        PointKind::FlightService => "FSS",
    }
}

const fn airspace_kind(class: AirspaceClass) -> &'static str {
    match class {
        AirspaceClass::B => "Class B",
        AirspaceClass::C => "Class C",
        AirspaceClass::D => "Class D",
        AirspaceClass::Restricted => "Restricted",
        AirspaceClass::Prohibited => "Prohibited",
        AirspaceClass::Warning => "Warning",
        AirspaceClass::Alert => "Alert",
        AirspaceClass::Military => "MOA",
        AirspaceClass::Other => "Other",
    }
}

const fn advisory_name(kind: AdvisoryKind) -> &'static str {
    match kind {
        AdvisoryKind::FlightRestriction => "TFR",
        AdvisoryKind::Sigmet => "SIGMET",
        AdvisoryKind::Airmet => "AIRMET",
        AdvisoryKind::PilotReport => "PIREP",
    }
}

fn feet(ft: f64, datum: &str) -> String {
    format!("{ft:.0}FT{datum}")
}

/// A limit of an airspace.
fn limit(ft: f64) -> String {
    if ft < 50.0 {
        "SFC".to_owned()
    } else {
        feet(ft, " MSL")
    }
}

impl<'a> Feature<'a> {
    /// The place the pointer stands on for it; none leaves it where it is.
    pub(super) const fn at(&self) -> Option<LatLon> {
        match self {
            Self::Point(point) => Some(point.at),
            Self::Traffic(track) => Some(track.traffic.at),
            Self::Weather(metar) => Some(metar.at),
            Self::Obstacle(obstacle) => Some(obstacle.at),
            Self::Advisory(_) | Self::Airway(_) | Self::Airspace(_) => None,
        }
    }

    /// Its point, when it is one.
    pub(super) const fn point(&self) -> Option<&'a NavPoint> {
        match self {
            Self::Point(point) => Some(point),
            _ => None,
        }
    }

    /// What it is and its name.
    pub(super) fn named(&self) -> (&'static str, String) {
        match self {
            Self::Point(point) => (point_kind(point.kind), point.ident.clone()),
            Self::Traffic(track) => ("Traffic", track.traffic.ident.clone()),
            Self::Weather(metar) => ("Weather Info", format!("{} METAR", metar.ident)),
            Self::Advisory(advisory) => ("Weather Info", advisory_name(advisory.kind).to_owned()),
            Self::Obstacle(_) => ("Obstacle", "Obstacle".to_owned()),
            Self::Airway(leg) => ("Airway", leg.route.clone()),
            Self::Airspace(space) => ("Airspace", space.name.clone()),
        }
    }

    /// The lines of the box over the map.
    pub(super) fn lines(&self) -> Vec<String> {
        match self {
            Self::Point(point) => {
                let mut lines = vec![point.ident.clone()];
                if point.name != point.ident && !point.name.is_empty() {
                    lines.push(point.name.to_uppercase());
                }
                lines.extend(point.elevation_ft.map(|ft| feet(ft, " MSL")));
                lines
            }
            Self::Weather(metar) => vec![metar.text.clone()],
            Self::Advisory(advisory) => vec![advisory.text.clone()],
            Self::Airway(leg) => {
                let mut lines = vec![leg.route.clone()];
                lines.extend(leg.minimum_ft.map(|ft| format!("MEA {}", feet(ft, ""))));
                lines
            }
            Self::Traffic(_) | Self::Obstacle(_) | Self::Airspace(_) => {
                let (_, name) = self.named();
                let facts = self.facts().into_iter();
                let facts = facts.map(|(name, value)| format!("{name} {value}"));
                std::iter::once(name).chain(facts).collect()
            }
        }
    }

    fn facts(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Traffic(track) => {
                let traffic = &track.traffic;
                let above = track.above_ft.map(|ft| format!("{ft:+.0}FT"));
                let mut facts = vec![
                    (
                        "Relative Altitude",
                        above.unwrap_or_else(|| "____FT".to_owned()),
                    ),
                    ("Distance", format!("{}NM", distance(track.distance_nm))),
                    ("Ground Speed", format!("{:.0}KT", traffic.ground_speed_kt)),
                ];
                facts.push(("Vertical Speed", format!("{:+.0}FPM", traffic.vs_fpm)));
                facts
            }
            Self::Obstacle(obstacle) => vec![
                ("Top", feet(obstacle.top_msl_ft, " MSL")),
                ("Height", feet(obstacle.height_ft, " AGL")),
                (
                    "Lighting",
                    if obstacle.lighted {
                        "Lighted"
                    } else {
                        "Unlighted"
                    }
                    .to_owned(),
                ),
            ],
            Self::Airway(leg) => {
                let [from, to] = &leg.ends;
                let minimum = leg.minimum_ft.map(|ft| feet(ft, ""));
                vec![
                    ("MEA", minimum.unwrap_or_else(|| "_____FT".to_owned())),
                    (
                        "Distance",
                        format!("{}NM", distance(from.at.distance_nm(to.at))),
                    ),
                ]
            }
            Self::Airspace(space) => vec![
                ("Class", airspace_kind(space.class).to_owned()),
                ("Ceiling", limit(space.ceiling_ft)),
                ("Floor", limit(space.floor_ft)),
            ],
            Self::Point(_) | Self::Weather(_) | Self::Advisory(_) => Vec::new(),
        }
    }

    /// All that is known of it, for its window. A point has a page instead.
    pub(super) fn told(&self) -> Told {
        let (kind, name) = self.named();
        let kind = match self {
            Self::Airway(leg) => match leg.level {
                AirwayLevel::Low => "Low Altitude Airway",
                AirwayLevel::High => "High Altitude Airway",
            },
            _ => kind,
        };
        let text = match self {
            Self::Weather(metar) => format!("{}\n\n{}", metar.text, metar.forecast),
            Self::Advisory(advisory) => advisory.text.clone(),
            _ => String::new(),
        };
        let points = match self {
            Self::Airway(leg) => leg.ends.to_vec(),
            _ => Vec::new(),
        };
        Told {
            kind,
            name,
            facts: self.facts(),
            text,
            points,
        }
    }
}
