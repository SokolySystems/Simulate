//! What a display remembers for itself: its page, its windows and its map. Everything
//! else is the avionics' and shared.

mod hazards;
mod look;

use std::collections::HashMap;

use sim3x_avionics::Suite;
use sim3x_avionics::earth::{LatLon, wrap_180};
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::settings::{DisplaySetup, Inset, Side, StartupPage};

use super::act::{ListId, Nearest, Page, PlanWindow, PointFor, Popup, Tabs};
use super::draft::Draft;
use super::level::VolumeWatch;
use super::planning::Worked;

pub(crate) use hazards::{HazardLook, look_ahead_s};
pub(crate) use look::{BARS, MapLook, RANGES_NM, nearest_range, north_is_set};

/// What half the width of a small map spans at first, by its place in the list of ranges:
/// 8 nautical miles.
const FIRST_INSET: usize = 12;

/// Scale bars across half the width of a small map.
const INSET_BARS: f64 = 2.65;
/// Seconds the heading stays drawn on the map's compass arc.
const HEADING_S: f64 = 10.0;
/// How far the heading turns before it is drawn again, degrees.
const TURNED_DEG: f64 = 10.0;

/// What the maps on the screen look at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sight {
    pub(crate) centre: LatLon,
    /// What half of its width spans, nautical miles.
    pub(crate) reach_nm: f64,
    /// What its scale bar spans, nautical miles.
    pub(crate) scale_nm: f64,
}

/// A heading drawn on the map's compass arc.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeadingDrawn {
    heading_deg: f64,
    until_s: f64,
}

/// Screens the display can go back through.
const REMEMBERED: usize = 24;

/// What is on the screen, less the windows over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Screen {
    split: bool,
    page: Page,
}

/// What a display remembers for itself.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct State {
    /// The start-up page is still up.
    pub(crate) starting: bool,
    /// The host passes the start-up page.
    pub(crate) passing: bool,
    /// The flight instruments share the screen with a page.
    pub(crate) split: bool,
    pub(crate) page: Page,
    /// The last page that was not among the nearest.
    pub(crate) main_page: Page,
    /// The screens before this one, the last at the end.
    pub(crate) before: Vec<Screen>,
    pub(crate) popups: Vec<Popup>,
    pub(crate) map: MapLook,
    /// The flight plan that is being changed on the map.
    pub(crate) draft: Option<Draft>,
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
    heading: Option<HeadingDrawn>,
    /// The accelerometer that came up by itself was put away.
    pub(crate) g_away: bool,
    /// When the present traffic alert began, seconds.
    pub(crate) traffic_since_s: Option<f64>,
    /// What the pilot is looking for a waypoint on the map for.
    pub(crate) picking: Option<PointFor>,
    /// The kind of landmark the present position is given from.
    pub(crate) landmark: Option<PointKind>,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            starting: true,
            passing: false,
            split: true,
            page: Page::Map,
            main_page: Page::Map,
            before: Vec::new(),
            popups: Vec::new(),
            map: MapLook::default(),
            draft: None,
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
            heading: None,
            g_away: false,
            traffic_since_s: None,
            picking: None,
            landmark: None,
        }
    }

    /// Follows what the avionics did since the last frame.
    pub(crate) fn follow(&mut self, suite: &Suite, now_s: f64) {
        if std::mem::take(&mut self.passing) && self.starting {
            self.begin(&suite.settings.display);
        }
        // A waypoint the pilot chose stays until the display would choose it too.
        let chosen = Self::chosen(suite).map(|point| (&point.ident, point.kind));
        let looked_up = self.looked_up.as_ref();
        if looked_up.map(|point| (&point.ident, point.kind)) == chosen {
            self.looked_up = None;
        }
        self.map.follow(suite);
        self.follow_heading(suite, now_s);
        self.g_away &= super::pfd::calls_for_g(suite);
        let traffic = suite.hazards.traffic_alert();
        self.traffic_since_s = traffic.map(|_| self.traffic_since_s.unwrap_or(now_s));
    }

    /// The heading comes up on the compass arc with the map, and again after a turn.
    fn follow_heading(&mut self, suite: &Suite, now_s: f64) {
        let arc = self.split && self.page == Page::Map && suite.settings.map.compass_arc;
        let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
        let Some(heading_deg) = heading.filter(|_| arc) else {
            self.heading = None;
            return;
        };
        let turned = |drawn: HeadingDrawn| wrap_180(heading_deg - drawn.heading_deg).abs();
        if self.heading.is_none_or(|drawn| turned(drawn) > TURNED_DEG) {
            self.heading = Some(HeadingDrawn {
                heading_deg,
                until_s: now_s + HEADING_S,
            });
        }
    }

    /// Whether the compass arc shows the heading now.
    pub(crate) fn heading_drawn(&self, now_s: f64) -> bool {
        self.heading.is_some_and(|drawn| now_s < drawn.until_s)
    }

    /// What the maps on the screen look at.
    pub(crate) fn sight(&self, suite: &Suite) -> Option<Sight> {
        if let Some(look) = super::popup::flight_look(self, suite) {
            return Some(look);
        }
        let here = suite.flight.last_fix.map(|fix| fix.at);
        if !self.split {
            let insets = suite.settings.pfd.insets.iter().zip(self.inset_range);
            let maps = insets.filter(|(kind, _)| **kind == Inset::Map);
            let widest = maps.map(|(_, range)| range).max()?;
            let reach_nm = RANGES_NM.get(widest).copied()?;
            return here.map(|centre| Sight {
                centre,
                reach_nm,
                scale_nm: nearest_range(reach_nm / INSET_BARS),
            });
        }
        let subject = self.subject(suite).filter(|_| self.page == Page::Waypoint);
        let subject = subject.map(|point| point.at);
        let centre = self.map.centre.or(subject).or(here)?;
        Some(Sight {
            centre,
            reach_nm: self.map.range_nm(),
            scale_nm: self.map.scale_nm(),
        })
    }

    /// The flight plan the window on top works on.
    pub(crate) fn worked_on(&self) -> Worked {
        Worked::beneath(&self.popups)
    }

    /// Closes the windows over the plan being worked on: all of them when it is the
    /// active one.
    pub(crate) fn back_to_plan(&mut self) {
        let stored = |popup: &Popup| {
            use PlanWindow::{Options, Stored};
            matches!(popup, Popup::Plan(Stored(_) | Options(_)))
        };
        let kept = self.popups.iter().rposition(stored);
        self.popups.truncate(kept.map_or(0, |last| last + 1));
        self.fresh_popup();
    }

    /// The waypoint its page shows: the one looked up, else the one the display chooses.
    pub(crate) fn subject<'a>(&'a self, suite: &'a Suite) -> Option<&'a NavPoint> {
        self.looked_up.as_ref().or_else(|| Self::chosen(suite))
    }

    /// The nearer of the airports of the plan, else the nearest airport.
    fn chosen(suite: &Suite) -> Option<&NavPoint> {
        let here = suite.sensed.gps.map(|fix| fix.at);
        let far = |point: &NavPoint| here.map_or(0.0, |at| at.distance_nm(point.at));
        let plan = &suite.fms.plan;
        let points = plan.points.iter().map(|planned| &planned.point);
        let planned = points
            .chain(plan.destination())
            .filter(|point| point.kind == PointKind::Airport)
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        planned.or(suite.nearest_airport.as_ref())
    }

    /// Zooms an inset map in, or out when negative.
    pub(crate) fn zoom_inset(&mut self, inset: usize, steps: i32) {
        let last = RANGES_NM.len() as i32 - 1;
        if let Some(range) = self.inset_range.get_mut(inset) {
            *range = (*range as i32 - steps).clamp(0, last) as usize;
        }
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
        self.turn_to(Screen { split: true, page });
    }

    /// Splits the screen or joins it.
    pub(crate) fn toggle_split(&mut self) {
        self.turn_to(Screen {
            split: !self.split,
            page: self.page,
        });
    }

    /// Returns to the screen before this one, if there was one.
    pub(crate) fn return_to_last(&mut self) {
        if let Some(screen) = self.before.pop() {
            self.put(screen);
        }
    }

    /// Goes from the start-up page to what the pilot has chosen to begin with.
    pub(crate) fn begin(&mut self, setup: &DisplaySetup) {
        self.starting = false;
        self.put(Screen {
            split: setup.starts_split,
            page: first_page(setup.startup_page),
        });
    }

    fn turn_to(&mut self, screen: Screen) {
        let now = Screen {
            split: self.split,
            page: self.page,
        };
        if screen != now {
            self.before.push(now);
            let forgotten = self.before.len().saturating_sub(REMEMBERED);
            self.before.drain(..forgotten);
        }
        self.put(screen);
    }

    fn put(&mut self, screen: Screen) {
        if !matches!(screen.page, Page::Nearest(_)) {
            self.main_page = screen.page;
        }
        self.page = screen.page;
        self.split = screen.split;
        self.picking = None;
        self.draft = None;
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

/// The page the display begins with.
const fn first_page(chosen: StartupPage) -> Page {
    match chosen {
        StartupPage::Auto | StartupPage::Map => Page::Map,
        StartupPage::Charts => Page::Charts,
        StartupPage::Plan => Page::Plan,
        StartupPage::Weather => Page::Weather,
        StartupPage::Terrain => Page::Terrain,
        StartupPage::Info => Page::Info,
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
        Nearest::User,
        Nearest::City,
        Nearest::Centre,
        Nearest::FlightService,
        Nearest::VisualPoint,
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
