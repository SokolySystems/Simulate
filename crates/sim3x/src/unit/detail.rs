//! What a map shows at its range: as far as each feature is set to be shown, and as far as
//! the pilot has not decluttered it.

use sim_glass::{MapDetail, MapProjection};

use sim3x_avionics::Suite;
use sim3x_avionics::navdata::{
    AirportMark, AirportSize, AirspaceClass, AirwayLevel, NavaidKind, NavaidMark, PointKind,
};
use sim3x_avionics::suite::settings::{MapSetup, MapType, Shown, TextSize};

use super::View;
use super::act::Page;
use super::state::State;
use super::symbols::Ground;

/// The most a map can be decluttered.
pub(crate) const DECLUTTERED: u8 = 3;

/// Until when a feature is shown.
#[derive(Debug, Clone, Copy)]
struct Until {
    /// The widest range at which it does not crowd the map, nautical miles.
    auto_nm: f64,
    /// The last step of decluttering that keeps it.
    step: u8,
}

const fn until(auto_nm: f64, step: u8) -> Until {
    Until { auto_nm, step }
}

const LARGE_AIRPORTS: Until = until(120.0, 2);
const MEDIUM_AIRPORTS: Until = until(30.0, 2);
const SMALL_AIRPORTS: Until = until(8.0, 2);
const RUNWAYS: Until = until(1.2, DECLUTTERED);
const RUNWAY_EXTENSIONS: Until = until(5.0, 2);
const RUNWAY_NUMBERS: Until = until(5.0, 2);
const VISUAL_POINTS: Until = until(5.0, 2);
const RADIO_RANGES: Until = until(20.0, 2);
const BEACONS: Until = until(12.0, 2);
const FIXES: Until = until(3.0, 2);
const USER_POINTS: Until = until(20.0, 1);
const LARGE_AIRSPACES: Until = until(30.0, 1);
const SMALL_AIRSPACES: Until = until(12.0, 1);
const PROHIBITED: Until = until(30.0, DECLUTTERED);
const ALTITUDE_LABELS: Until = until(12.0, 1);
const AIRWAYS: Until = until(20.0, 2);
const AIRWAY_NAMES: Until = until(12.0, 2);
const ROADS: Until = until(12.0, 0);
const DIAGRAMS: Until = until(0.5, DECLUTTERED);
/// The widest range at which obstacles are shown, nautical miles.
const OBSTACLES_NM: f64 = 3.0;
/// The same on the page of the terrain, which always shows them, nautical miles.
const TERRAIN_OBSTACLES_NM: f64 = 12.0;

/// What a map shows at its range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shows {
    setup: MapSetup,
    /// How far the pilot has decluttered it, to [`DECLUTTERED`].
    step: u8,
    /// Its range: what its scale bar spans, nautical miles.
    range_nm: f64,
    /// It is the map of the terrain.
    terrain: bool,
    ground: Ground,
    /// It is coloured for the night.
    night: bool,
}

impl Shows {
    /// What the maps on the screen show when their scale bar spans `range_nm`.
    pub(crate) fn of(suite: &Suite, state: &State, range_nm: f64) -> Self {
        let setup = suite.settings.map;
        let page = state.split.then_some(state.page);
        // The maps of the weather and of the terrain have a ground of their own.
        let plain = matches!(page, None | Some(Page::Map | Page::Plan | Page::Waypoint));
        let white = plain && setup.map_type == MapType::Ifr;
        Self {
            setup,
            step: if matches!(page, None | Some(Page::Map)) {
                state.map.declutter
            } else {
                0
            },
            range_nm,
            terrain: page == Some(Page::Terrain),
            ground: if white {
                Ground::White
            } else {
                Ground::Coloured
            },
            night: super::page::night(suite, suite.settings.display.map_colours),
        }
    }

    /// What `map` shows.
    pub(crate) fn on(view: &View<'_>, map: &MapProjection) -> Self {
        Self::of(view.suite, view.state, super::page::scale_nm(map))
    }

    fn shows(&self, set: Shown, until: Until) -> bool {
        let auto_nm = until.auto_nm * self.setup.detail.stretch();
        self.step <= until.step && set.at(self.range_nm, auto_nm)
    }

    /// What the symbols stand on.
    pub(crate) const fn ground(&self) -> Ground {
        self.ground
    }

    fn airports_of(&self, size: AirportSize) -> bool {
        let set = &self.setup.airports;
        match size {
            AirportSize::Large => self.shows(set.large, LARGE_AIRPORTS),
            AirportSize::Medium => self.shows(set.medium, MEDIUM_AIRPORTS),
            AirportSize::Small => self.shows(set.small, SMALL_AIRPORTS),
        }
    }

    /// Whether airports of any size are shown.
    pub(crate) fn airports(&self) -> bool {
        [AirportSize::Large, AirportSize::Medium, AirportSize::Small]
            .into_iter()
            .any(|size| self.airports_of(size))
    }

    pub(crate) fn airport(&self, mark: &AirportMark) -> bool {
        self.airports_of(mark.size())
    }

    /// Whether navaids of any kind are shown.
    pub(crate) fn navaids(&self) -> bool {
        self.navaids_of(NavaidKind::Vor) || self.navaids_of(NavaidKind::Ndb)
    }

    fn navaids_of(&self, kind: NavaidKind) -> bool {
        let until = if kind == NavaidKind::Ndb {
            BEACONS
        } else {
            RADIO_RANGES
        };
        self.shows(self.setup.navaids.of(kind), until)
    }

    pub(crate) fn navaid(&self, mark: &NavaidMark) -> bool {
        self.navaids_of(mark.kind)
    }

    /// Whether fixes, visual reporting points or stored waypoints are shown.
    pub(crate) fn place(&self, kind: PointKind) -> bool {
        match kind {
            PointKind::VisualPoint => self.shows(self.setup.airports.visual_points, VISUAL_POINTS),
            PointKind::User => self.shows(self.setup.navaids.user_points, USER_POINTS),
            _ => self.shows(self.setup.navaids.fixes, FIXES),
        }
    }

    /// The size of the letters beside a point of `kind`.
    pub(crate) const fn text(&self, kind: PointKind) -> TextSize {
        match kind {
            PointKind::Airport | PointKind::VisualPoint => self.setup.airports.text,
            _ => self.setup.navaids.text,
        }
    }

    pub(crate) fn airways(&self, level: AirwayLevel) -> bool {
        self.setup.navaids.airways.show(level) && self.shows(Shown::Auto, AIRWAYS)
    }

    pub(crate) fn airway_names(&self) -> bool {
        self.shows(Shown::Auto, AIRWAY_NAMES)
    }

    /// Whether anything is shown for which an airport's runways must be known.
    pub(crate) fn runways(&self) -> bool {
        self.pavement() || self.runway_extensions() || self.runway_numbers()
    }

    /// Whether airports are drawn as their runways instead of by a symbol.
    pub(crate) fn pavement(&self) -> bool {
        self.shows(Shown::Auto, RUNWAYS)
    }

    pub(crate) fn runway_extensions(&self) -> bool {
        self.shows(self.setup.airports.runway_extensions, RUNWAY_EXTENSIONS)
    }

    pub(crate) fn runway_numbers(&self) -> bool {
        self.shows(self.setup.airports.runway_numbers, RUNWAY_NUMBERS)
    }

    /// Whether an airport's taxiways, aprons and buildings are shown.
    pub(crate) fn diagrams(&self) -> bool {
        self.setup.airports.diagrams && self.shows(Shown::Auto, DIAGRAMS)
    }

    pub(crate) fn airspace(&self, class: AirspaceClass) -> bool {
        let until = match class {
            AirspaceClass::Prohibited => PROHIBITED,
            AirspaceClass::D | AirspaceClass::Alert => SMALL_AIRSPACES,
            _ => LARGE_AIRSPACES,
        };
        self.shows(self.setup.airspaces.of(class), until)
    }

    pub(crate) fn altitude_labels(&self) -> bool {
        self.shows(self.setup.airspaces.labels, ALTITUDE_LABELS)
    }

    /// Whether airspaces far from the aircraft's altitude are faint.
    pub(crate) fn sorts_airspace(&self) -> bool {
        self.setup.sorts_airspace_by_altitude()
    }

    pub(crate) fn obstacles(&self) -> bool {
        if self.terrain {
            self.range_nm <= TERRAIN_OBSTACLES_NM
        } else {
            self.setup.layers.obstacles && self.range_nm <= OBSTACLES_NM
        }
    }

    /// Whether advisories other than flight restrictions are shown.
    pub(crate) const fn weather_areas(&self) -> bool {
        self.step <= 1
    }

    /// Which parts of the ground a host draws beneath the map.
    pub(crate) fn ground_parts(&self) -> MapDetail {
        let layers = &self.setup.layers;
        let white = self.ground == Ground::White;
        MapDetail {
            topography: layers.topography && !white,
            white,
            night: self.night,
            water: true,
            roads: layers.roads && self.shows(Shown::Auto, ROADS),
            places: layers.cities && self.step == 0,
            borders: true,
            airport_surface: self.diagrams(),
        }
    }
}
