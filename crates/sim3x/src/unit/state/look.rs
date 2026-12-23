//! What a map looks at, and at what range.

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon};
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::settings::MapOrientation;

use super::super::act::MapAct;
use super::super::detail::DECLUTTERED;

/// The ranges of a map, nautical miles: what its scale bar spans. The closest are round
/// numbers of feet.
pub(crate) const RANGES_NM: [f64; 23] = [
    200.0 / FEET_PER_NM,
    300.0 / FEET_PER_NM,
    500.0 / FEET_PER_NM,
    800.0 / FEET_PER_NM,
    0.2,
    0.3,
    0.5,
    0.8,
    1.2,
    2.0,
    3.0,
    5.0,
    8.0,
    12.0,
    20.0,
    30.0,
    50.0,
    80.0,
    120.0,
    200.0,
    300.0,
    500.0,
    800.0,
];
/// The range a map starts with, by its place in the list: 3 nautical miles.
const FIRST_RANGE: usize = 10;
/// Scale bars across half the width of a page's map.
pub(crate) const BARS: f64 = 5.0;
/// The closest range the display chooses in flight, by its place in the list: 0.5 nautical
/// miles. Closer in, a waypoint is passed before the map can be read.
const CLOSEST_FLOWN: usize = 6;
/// The range that shows the diagram of an airport, by its place in the list: 0.2 nautical
/// miles.
const DIAGRAM_RANGE: usize = 4;
/// How near an airport an aircraft on the ground has landed there, nautical miles.
const AT_AIRPORT_NM: f64 = 3.0;

/// The range nearest to `nm`.
pub(crate) fn nearest_range(nm: f64) -> f64 {
    let off = |range: &f64| (range / nm).ln().abs();
    RANGES_NM
        .into_iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(nm)
}

/// What a map looks at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MapLook {
    /// Index of the range.
    pub(crate) range: usize,
    /// Where it was dragged to; none follows the aircraft.
    pub(crate) centre: Option<LatLon>,
    /// The arrow has turned it north, or away from it, against what is set.
    pub(crate) turned_north: Option<bool>,
    set: Set,
    /// The place being looked at.
    pub(crate) cursor: Option<LatLon>,
    /// Which of the things at that place, counted from the nearest, on past the last and
    /// back past the first.
    pub(crate) feature: i32,
    /// A distance is being measured.
    pub(crate) measuring: bool,
    /// Where it is measured from.
    pub(crate) measured_from: Option<LatLon>,
    /// How much of the map the pilot has removed, in steps.
    pub(crate) declutter: u8,
    chosen: Chosen,
}

impl Default for MapLook {
    fn default() -> Self {
        Self {
            range: FIRST_RANGE,
            centre: None,
            turned_north: None,
            set: Set::default(),
            cursor: None,
            feature: 0,
            measuring: false,
            measured_from: None,
            declutter: 0,
            chosen: Chosen::default(),
        }
    }
}

/// Which way the pilot has set the map to be turned.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Set {
    orientation: MapOrientation,
    north: bool,
}

/// Whether what is set puts north up on a map whose scale bar spans `scale_nm`.
pub(crate) fn north_is_set(suite: &Suite, scale_nm: f64) -> bool {
    let setup = &suite.settings.map;
    setup.orientation == MapOrientation::NorthUp
        || setup.north_up_above_nm.is_some_and(|nm| scale_nm > nm)
        || (setup.north_up_on_ground && suite.sensed.on_ground)
}

/// What the display chooses the range by.
#[derive(Debug, Clone, Default, PartialEq)]
struct Chosen {
    /// The pilot set a range since, which holds.
    overridden: bool,
    waypoint: Option<String>,
    alert: bool,
    flew: bool,
    landed: bool,
}

/// The airport the flight leads to.
fn destination(suite: &Suite) -> Option<&NavPoint> {
    let planned = suite.fms.plan.points.iter().map(|planned| &planned.point);
    let direct = suite.fms.leg.iter().map(|leg| &leg.to.point);
    let mut airports = planned
        .chain(direct)
        .filter(|point| point.kind == PointKind::Airport);
    airports.next_back()
}

impl Chosen {
    /// Notes what happened, and lets go of the pilot's range where that ends it: at the
    /// next waypoint, at an alert, and as the aircraft takes off or lands.
    fn note(&mut self, suite: &Suite) {
        let waypoint = suite.fms.leg.as_ref().map(|leg| &leg.to.point.ident);
        let alert = suite.hazards.terrain.is_some() || suite.hazards.traffic_alert().is_some();
        let grounded = suite.sensed.on_ground;
        let took_off = !grounded && !self.flew;
        let landed = grounded && self.flew && at_destination(suite);
        if waypoint != self.waypoint.as_ref() || (alert && !self.alert) || took_off || landed {
            self.overridden = false;
        }
        self.waypoint = waypoint.cloned();
        self.alert = alert;
        self.flew = !grounded;
        self.landed = grounded && (self.landed || landed);
    }
}

fn at_destination(suite: &Suite) -> bool {
    let here = suite.sensed.gps.map(|fix| fix.at);
    let to = destination(suite).map(|airport| airport.at);
    let apart = here.zip(to).map(|(here, to)| here.distance_nm(to));
    apart.is_some_and(|nm| nm < AT_AIRPORT_NM)
}

impl MapLook {
    /// What half the width of the page's map spans, nautical miles.
    pub(crate) fn range_nm(&self) -> f64 {
        self.scale_nm() * BARS
    }

    /// The range, nautical miles: what the scale bar spans.
    pub(crate) fn scale_nm(&self) -> f64 {
        RANGES_NM.get(self.range).copied().unwrap_or(3.0)
    }

    /// Zooms in, or out when negative, as the pilot asks.
    pub(crate) fn zoom(&mut self, steps: i32) {
        let last = RANGES_NM.len() as i32 - 1;
        self.range = (self.range as i32 - steps).clamp(0, last) as usize;
        self.chosen.overridden = true;
    }

    /// Follows what the avionics did: the way that is set to be up, and the range.
    pub(super) fn follow(&mut self, suite: &Suite) {
        self.follow_range(suite);
        let set = Set {
            orientation: suite.settings.map.orientation,
            north: north_is_set(suite, self.scale_nm()),
        };
        // What the arrow did is against what was set then, and ends with it.
        if set != self.set {
            self.turned_north = None;
        }
        self.set = set;
    }

    /// Takes the smallest range that clearly shows the active waypoint, or after landing
    /// the diagram of the airport.
    fn follow_range(&mut self, suite: &Suite) {
        self.chosen.note(suite);
        let guided = suite.settings.map.auto_zoom && !self.chosen.overridden;
        if !guided || self.centre.is_some() {
            return;
        }
        if self.chosen.landed {
            self.range = DIAGRAM_RANGE;
        } else if let Some(guidance) = suite.fms.guidance {
            self.range = self.smallest_showing(guidance.distance_nm);
        }
    }

    /// The smallest range that shows what is `distance_nm` away well inside its edge.
    fn smallest_showing(&self, distance_nm: f64) -> usize {
        let shows = |(index, range): (usize, &f64)| {
            // A waypoint at the limit of a range would else turn it to and fro.
            let part = if index < self.range { 0.8 } else { 0.9 };
            index >= CLOSEST_FLOWN && range * BARS * part >= distance_nm
        };
        let smallest = RANGES_NM.iter().enumerate().position(shows);
        smallest.unwrap_or(RANGES_NM.len() - 1)
    }

    /// Looks at the country within so many miles of a place.
    pub(crate) fn show(&mut self, middle: LatLon, reach_nm: f64) {
        self.act(MapAct::Recentre);
        self.centre = Some(middle);
        self.range = self.smallest_showing(reach_nm);
    }

    /// Does what a map button does.
    pub(crate) fn act(&mut self, act: MapAct) {
        match act {
            MapAct::Zoom(steps) => self.zoom(steps),
            MapAct::Recentre => {
                self.centre = None;
                self.cursor = None;
                self.measuring = false;
                self.measured_from = None;
            }
            MapAct::Measure => {
                self.measuring = true;
                self.measured_from = None;
            }
            MapAct::Reference(at) => self.measured_from = Some(at),
            MapAct::Declutter(step) => self.declutter = step.min(DECLUTTERED),
            MapAct::ToggleNorth => {
                self.turned_north = match self.turned_north {
                    Some(_) => None,
                    None => Some(!self.set.north),
                };
            }
            MapAct::TurnFeature(by) => self.feature = self.feature.wrapping_add(by),
            MapAct::Go(at) => {
                self.centre = Some(at);
                self.cursor = Some(at);
            }
            MapAct::Look => {}
        }
    }

    /// Whether something on the map is pointed at.
    pub(crate) const fn points(&self) -> bool {
        self.cursor.is_some() || self.measuring
    }
}
