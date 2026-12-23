//! What a display remembers for itself: its page, its windows and its map. Everything
//! else is the avionics' and shared.

mod hazards;

use std::collections::HashMap;

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{FEET_PER_NM, LatLon};
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::settings::Side;

use super::act::{ListId, MapAct, Nearest, Page, Popup, Tabs};
use super::level::VolumeWatch;

pub(crate) use hazards::{HazardLook, look_ahead_s};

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
const BARS: f64 = 5.0;
/// What half the width of a small map spans at first, by its place in the list of ranges:
/// 8 nautical miles.
const FIRST_INSET: usize = 12;

/// What a map looks at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MapLook {
    /// Index of the range.
    pub(crate) range: usize,
    /// Where it was dragged to; none follows the aircraft.
    pub(crate) centre: Option<LatLon>,
    /// North is up whatever the setup says.
    pub(crate) north_up: bool,
    /// The place being looked at.
    pub(crate) cursor: Option<LatLon>,
    /// Which of the things at that place.
    pub(crate) feature: usize,
    /// Where a distance is measured from.
    pub(crate) measured_from: Option<LatLon>,
    /// The range the display chose for itself, for the waypoint it was chosen for; the
    /// pilot's own range holds until the next waypoint.
    chosen_for: Option<String>,
}

impl Default for MapLook {
    fn default() -> Self {
        Self {
            range: FIRST_RANGE,
            centre: None,
            north_up: false,
            cursor: None,
            feature: 0,
            measured_from: None,
            chosen_for: None,
        }
    }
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

    /// Zooms in, or out when negative.
    pub(crate) fn zoom(&mut self, steps: i32) {
        let last = RANGES_NM.len() as i32 - 1;
        self.range = (self.range as i32 - steps).clamp(0, last) as usize;
    }

    /// Takes the smallest range that shows a waypoint `distance_nm` away, once for each
    /// waypoint.
    fn follow(&mut self, waypoint: &str, distance_nm: f64) {
        if self.chosen_for.as_deref() == Some(waypoint) {
            return;
        }
        self.chosen_for = Some(waypoint.to_owned());
        let shows = |range: &f64| *range * BARS >= distance_nm;
        let smallest = RANGES_NM.iter().position(shows);
        self.range = smallest.unwrap_or(RANGES_NM.len() - 1);
    }

    /// Does what a map button does.
    pub(crate) fn act(&mut self, act: MapAct) {
        match act {
            MapAct::Zoom(steps) => self.zoom(steps),
            MapAct::Recentre => {
                self.centre = None;
                self.cursor = None;
                self.measured_from = None;
            }
            MapAct::Measure => {
                self.measured_from = self.cursor.or(self.centre);
                self.cursor = self.measured_from;
            }
            MapAct::ToggleNorth => self.north_up = !self.north_up,
            MapAct::NextFeature => self.feature = self.feature.wrapping_add(1),
            MapAct::Go(at) => {
                self.centre = Some(at);
                self.cursor = Some(at);
            }
            MapAct::Look => {}
        }
    }
}

/// What a display remembers for itself.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct State {
    /// The start-up page is still up.
    pub(crate) starting: bool,
    /// The flight instruments share the screen with a page.
    pub(crate) split: bool,
    pub(crate) page: Page,
    /// The last page that was not among the nearest.
    pub(crate) main_page: Page,
    pub(crate) popups: Vec<Popup>,
    pub(crate) map: MapLook,
    /// What half the width of the inset maps spans, by window, as places in the list of
    /// ranges.
    pub(crate) inset_range: [usize; 2],
    pub(crate) tabs: HashMap<Tabs, usize>,
    pub(crate) scrolls: HashMap<ListId, f32>,
    /// The widget the knob is on, counted among those that can be pressed.
    pub(crate) focus: Option<usize>,
    /// The knobs do their other job until this moment, seconds.
    pub(crate) other_until_s: Option<f64>,
    /// The waypoint the waypoint page shows.
    pub(crate) looked_up: Option<NavPoint>,
    /// The waypoint the direct-to window shows.
    pub(crate) direct: Option<NavPoint>,
    /// Why the last entry was not taken.
    pub(crate) refused: Option<&'static str>,
    /// The host draws terrain beneath the attitude indicator.
    pub(crate) terrain: bool,
    /// What it shows of the hazards.
    pub(crate) hazards: HazardLook,
    /// The volumes that changed lately.
    pub(crate) volumes: VolumeWatch,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            starting: true,
            split: true,
            page: Page::Map,
            main_page: Page::Map,
            popups: Vec::new(),
            map: MapLook::default(),
            inset_range: [FIRST_INSET; 2],
            tabs: HashMap::new(),
            scrolls: HashMap::new(),
            focus: None,
            other_until_s: None,
            looked_up: None,
            direct: None,
            refused: None,
            terrain: false,
            hazards: HazardLook::default(),
            volumes: VolumeWatch::default(),
        }
    }

    /// Follows what the avionics did since the last frame.
    pub(crate) fn follow(&mut self, suite: &Suite) {
        let guided = suite.settings.map.auto_zoom && self.map.centre.is_none();
        if let (true, Some(leg), Some(guidance)) = (guided, &suite.fms.leg, suite.fms.guidance) {
            self.map.follow(&leg.to.point.ident, guidance.distance_nm);
        }
    }

    /// What the maps on the screen look at, and as far as what range.
    pub(crate) fn looks_at(&self, suite: &Suite) -> Option<(LatLon, f64)> {
        let here = suite.sensed.gps.map(|fix| fix.at);
        if !self.split {
            let widest = self.inset_range.into_iter().max().unwrap_or(0);
            let range = RANGES_NM.get(widest).copied().unwrap_or(12.0);
            return here.map(|at| (at, range));
        }
        let subject = self.subject(suite).filter(|_| self.page == Page::Waypoint);
        let subject = subject.map(|point| point.at);
        let centre = self.map.centre.or(subject).or(here);
        centre.map(|at| (at, self.map.range_nm()))
    }

    /// The waypoint its page shows: the one looked up, else the nearer of the airports of
    /// the plan, else the nearest airport.
    pub(crate) fn subject<'a>(&'a self, suite: &'a Suite) -> Option<&'a NavPoint> {
        let here = suite.sensed.gps.map(|fix| fix.at);
        let far = |point: &NavPoint| here.map_or(0.0, |at| at.distance_nm(point.at));
        let points = suite.fms.plan.points.iter().map(|planned| &planned.point);
        let planned = points
            .filter(|point| point.kind == PointKind::Airport)
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        self.looked_up
            .as_ref()
            .or(planned)
            .or(suite.nearest_airport.as_ref())
    }

    pub(crate) fn tab(&self, tabs: Tabs) -> usize {
        self.tabs.get(&tabs).copied().unwrap_or(0)
    }

    pub(crate) fn scroll(&self, list: ListId) -> f32 {
        self.scrolls.get(&list).copied().unwrap_or(0.0)
    }

    /// Scrolls a list down by `px`, as far as `limit`.
    pub(crate) fn scroll_by(&mut self, list: ListId, px: f32, limit: u32) {
        let at = self.scroll(list) + px;
        self.scrolls.insert(list, at.clamp(0.0, limit as f32));
    }

    /// Turns to `page`, splitting the screen when the flight instruments fill it.
    pub(crate) fn show(&mut self, page: Page) {
        if !matches!(page, Page::Nearest(_)) {
            self.main_page = page;
        }
        self.page = page;
        self.split = true;
        self.popups.clear();
        self.scrolls.remove(&ListId::Page);
        self.focus = None;
    }

    pub(crate) fn open(&mut self, popup: Popup) {
        self.popups.push(popup);
        self.fresh_popup();
    }

    pub(crate) fn close(&mut self) {
        self.popups.pop();
        self.fresh_popup();
    }

    /// A window just came up or went: lists start at their top and the knob on nothing.
    pub(crate) fn fresh_popup(&mut self) {
        self.scrolls.remove(&ListId::Popup);
        self.focus = None;
        self.refused = None;
    }

    /// The pages the outer ring turns through.
    pub(crate) fn pages(&self, suite: &Suite) -> Vec<Page> {
        if matches!(self.page, Page::Nearest(_)) {
            return nearest_pages(suite);
        }
        let mut pages = main_pages(suite);
        // Its own menu brings a page that was taken out back, as long as it is in sight.
        if !pages.contains(&self.page) {
            pages.push(self.page);
        }
        pages
    }

    /// Turns `by` pages on, stopping at the ends.
    pub(crate) fn turn_page(&mut self, by: i32, suite: &Suite) {
        let pages = self.pages(suite);
        let now = pages.iter().position(|page| *page == self.page);
        let last = pages.len() as i32 - 1;
        let next = (now.unwrap_or(0) as i32 + by).clamp(0, last.max(0)) as usize;
        if let Some(page) = pages.get(next) {
            self.show(*page);
        }
    }
}

/// The main pages this configuration has.
pub(crate) fn main_pages(suite: &Suite) -> Vec<Page> {
    let mut pages = vec![
        Page::Map,
        Page::Charts,
        Page::Waypoint,
        Page::Plan,
        Page::Weather,
        Page::Terrain,
        Page::Traffic,
        Page::Info,
        Page::Engine,
    ];
    pages.retain(|page| *page != Page::Traffic || suite.settings.hazards.traffic.page);
    if suite.settings.display.checklist_page {
        pages.push(Page::Checklists);
    }
    pages
}

/// The pages of what is nearest.
pub(crate) fn nearest_pages(_suite: &Suite) -> Vec<Page> {
    [
        Nearest::Airport,
        Nearest::Weather,
        Nearest::Vor,
        Nearest::Ndb,
        Nearest::Fix,
        Nearest::VisualPoint,
        Nearest::User,
        Nearest::City,
        Nearest::Centre,
        Nearest::FlightService,
        Nearest::Airspace,
    ]
    .map(Page::Nearest)
    .to_vec()
}

/// The page's full and short names.
pub(crate) const fn page_names(page: Page) -> [&'static str; 2] {
    match page {
        Page::Map => ["Map", "Map"],
        Page::Charts => ["Charts", "Cht"],
        Page::Waypoint => ["Waypoint", "Wpt"],
        Page::Plan => ["Active FPL", "FPL"],
        Page::Weather => ["Weather", "Wx"],
        Page::Terrain => ["Terrain", "Ter"],
        Page::Traffic => ["Traffic", "Trf"],
        Page::Info => ["Info", "Info"],
        Page::Engine => ["Engine", "Eng"],
        Page::Checklists => ["Checklists", "Chk"],
        Page::Nearest(nearest) => match nearest {
            Nearest::Airport => ["Nrst Apt", "Apt"],
            Nearest::Weather => ["Nrst Wx", "Wx"],
            Nearest::Vor => ["Nrst VOR", "VOR"],
            Nearest::Ndb => ["Nrst NDB", "NDB"],
            Nearest::Fix => ["Nrst Int", "INT"],
            Nearest::VisualPoint => ["Nrst VRP", "VRP"],
            Nearest::User => ["Nrst User", "USR"],
            Nearest::City => ["Nrst City", "CTY"],
            Nearest::Centre => ["Nrst ATC", "ATC"],
            Nearest::FlightService => ["Nrst FSS", "FSS"],
            Nearest::Airspace => ["Nrst Aspc", "ASPC"],
        },
    }
}

/// Which side the flight instruments are on when the screen is split.
pub(crate) fn instruments_left(suite: &Suite) -> bool {
    suite.settings.display.split_side == Side::Left
}
