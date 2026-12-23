//! The map, set up and pointed at in every way.

use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::settings::{
    Airways, ColourMode, DetailLevel, DisplaySetup, MapOrientation, MapType, Shown, Side,
};

use super::super::crew::Crew;
use super::super::drawn::{on_screen, projection};
use super::{Shot, set_map, settings, show_page as page};
use crate::unit::act::{Act, MapAct, Page, Popup, Tabs};

fn zoom(crew: &mut Crew, steps: i32) {
    crew.unit.state.map.act(MapAct::Zoom(steps));
    crew.pass(0.5);
}

fn show(crew: &mut Crew, change: impl FnOnce(&mut DisplaySetup)) {
    let mut display = settings(crew).display;
    change(&mut display);
    crew.flier.send(Command::Set(Setting::Display(display)));
    crew.pass(0.5);
}

/// Moves the map to `at` without pointing at anything.
fn look_at(crew: &mut Crew, at: LatLon) {
    crew.unit.state.map.act(MapAct::Go(at));
    crew.unit.state.map.cursor = None;
    crew.pass(0.5);
}

/// Touches `at`, turns to the thing there of the kind `kind` and opens what is known of it.
fn open(crew: &mut Crew, at: LatLon, kind: &str) {
    look_at(crew, at);
    crew.finger(&[on_screen(&projection(crew), at)]);
    for _ in 0..9 {
        let of_kind = |act: &Act| match act {
            Act::Open(Popup::Feature(told)) => told.kind.contains(kind),
            _ => false,
        };
        if crew.offers(of_kind) {
            crew.tap_on(of_kind);
            return;
        }
        crew.tap(&Act::Map(MapAct::TurnFeature(1)));
    }
    panic!("no {kind} there");
}

fn on_airway(crew: &Crew, ends: [&str; 2]) -> LatLon {
    let [from, to] = ends.map(|ident| crew.flier.world.named(ident, FIELD).remove(0).at);
    from.moved(from.course_deg(to), from.distance_nm(to) * 0.4)
}

fn ifr(crew: &mut Crew) {
    set_map(crew, |map| {
        map.map_type = MapType::Ifr;
        map.navaids.airways = Airways::Low;
    });
    crew.pass(0.5);
}

pub(super) const SHOTS: &[Shot] = &[
    ("20-map", |crew| page(crew, Page::Map)),
    ("20-map-near", |crew| zoom(crew, 3)),
    ("20-map-far", |crew| zoom(crew, -3)),
    ("20-map-every-airspace", |crew| {
        look_at(crew, FIELD.moved(0.0, 14.0));
        zoom(crew, -3);
    }),
    ("20-map-track-up-heading-just-shown", |crew| {
        set_map(crew, |map| map.orientation = MapOrientation::TrackUp);
        crew.pass(0.5);
    }),
    ("20-map-track-up", |crew| {
        set_map(crew, |map| map.orientation = MapOrientation::TrackUp);
        crew.pass(15.0);
    }),
    ("20-map-course-up", |crew| {
        set_map(crew, |map| map.orientation = MapOrientation::CourseUp);
        crew.pass(0.5);
    }),
    ("20-map-held-course", |crew| {
        crew.flier
            .send(Command::Plan(PlanCommand::Obs(Some(140.0))));
        zoom(crew, -1);
    }),
    ("20-map-airport-close", |crew| {
        look_at(crew, FIELD);
        zoom(crew, 7);
    }),
    ("20-map-pointer", |crew| {
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.pass(0.5);
    }),
    ("20-map-pointer-in-airspace", |crew| {
        crew.unit
            .state
            .map
            .act(MapAct::Go(FIELD.moved(275.0, 13.0)));
        crew.pass(0.5);
    }),
    ("20-map-pointer-on-an-airway", |crew| {
        set_map(crew, |map| map.navaids.airways = Airways::Low);
        let at = on_airway(crew, ["TSV", "GAMMA"]);
        crew.unit.state.map.act(MapAct::Go(at));
        crew.pass(0.5);
    }),
    ("20-map-measuring-begun", |crew| {
        crew.unit.state.map.act(MapAct::Measure);
        crew.pass(0.5);
    }),
    ("20-map-measuring", |crew| {
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.unit.state.map.act(MapAct::Measure);
        crew.unit.state.map.act(MapAct::Reference(FIELD));
        let airport = crew.flier.world.named("KABL", FIELD).remove(0);
        crew.unit.state.map.cursor = Some(airport.at);
        crew.pass(0.5);
    }),
    ("20-map-field-of-view", |crew| {
        set_map(crew, |map| {
            map.field_of_view = true;
            map.orientation = MapOrientation::TrackUp;
        });
        page(crew, Page::Map);
    }),
    ("20-map-ifr-no-satellites", |crew| {
        ifr(crew);
        crew.flier.gps = false;
        crew.pass(8.0);
    }),
    ("20-map-ifr-measuring", |crew| {
        set_map(crew, |map| {
            map.map_type = MapType::Ifr;
            map.navaids.airways = Airways::Low;
        });
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.unit.state.map.act(MapAct::Measure);
        crew.unit.state.map.act(MapAct::Reference(FIELD));
        // Between the ends of an airway.
        crew.unit.state.map.cursor = Some(FIELD.moved(115.0, 9.0));
        crew.pass(0.5);
    }),
    ("20-map-everything-on", |crew| {
        set_map(crew, |map| {
            map.glide_ring = true;
            map.fuel_range = true;
            map.best_airport_line = true;
            map.plan_info = true;
            map.navaids.fixes = Shown::On;
            map.navaids.airways = Airways::Both;
            map.layers.terrain = true;
        });
        crew.pass(0.5);
    }),
    ("20-map-detail-minus-1", |crew| declutter(crew, 1)),
    ("20-map-detail-minus-2", |crew| declutter(crew, 2)),
    ("20-map-detail-minus-3", |crew| declutter(crew, 3)),
    ("20-map-most-detail-far", |crew| {
        set_map(crew, |map| map.detail = DetailLevel::Most);
        zoom(crew, -3);
    }),
    ("20-map-airways-low-and-high", |crew| {
        set_map(crew, |map| map.navaids.airways = Airways::Both);
        zoom(crew, -2);
    }),
    ("20-map-relative-motion", |crew| {
        set_map(crew, |map| map.traffic.relative_vectors = true);
        crew.pass(0.5);
    }),
    ("20-map-ifr", ifr),
    ("20-map-ifr-near", |crew| {
        ifr(crew);
        look_at(crew, FIELD.moved(180.0, 5.0));
        zoom(crew, 1);
    }),
    ("20-map-ifr-track-up-far", |crew| {
        ifr(crew);
        set_map(crew, |map| map.orientation = MapOrientation::TrackUp);
        zoom(crew, -3);
    }),
    ("20-map-night-colours-right-side", |crew| {
        show(crew, |display| {
            display.map_colours = ColourMode::Night;
            display.split_side = Side::Right;
        });
    }),
    ("21-charts", |crew| page(crew, Page::Charts)),
    ("21-charts-with-plan-info", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::ActivateLeg(1)));
        set_map(crew, |map| map.plan_info = true);
        page(crew, Page::Charts);
    }),
    ("46-feature-airway-low", |crew| {
        set_map(crew, |map| map.navaids.airways = Airways::Both);
        let at = on_airway(crew, ["TSV", "GAMMA"]);
        open(crew, at, "Low");
    }),
    ("46-feature-airway-high", |crew| {
        set_map(crew, |map| map.navaids.airways = Airways::Both);
        let at = on_airway(crew, ["TSV", "COL"]);
        open(crew, at, "High");
    }),
    ("46-feature-airspace", |crew| {
        open(crew, FIELD.moved(275.0, 13.0), "Airspace");
    }),
    ("46-feature-weather", |crew| {
        crew.pass(0.5);
        let weather = crew.flier.suite.sensed.weather.as_ref();
        let at = weather.unwrap().metars[0].at;
        look_at(crew, at);
        crew.finger(&[on_screen(&projection(crew), at)]);
        let report = |act: &Act| matches!(act, Act::All(acts) if acts.contains(&Act::Tab(Tabs::Waypoint, 3)));
        while !crew.offers(report) {
            crew.tap(&Act::Map(MapAct::TurnFeature(1)));
        }
    }),
    ("46-feature-traffic", |crew| {
        crew.pass(0.5);
        let at = crew.flier.suite.hazards.traffic[0].traffic.at;
        open(crew, at, "Traffic");
    }),
];

fn declutter(crew: &mut Crew, step: u8) {
    crew.unit.state.map.act(MapAct::Declutter(step));
    crew.pass(0.5);
}
