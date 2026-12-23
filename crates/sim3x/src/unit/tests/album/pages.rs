//! The pages beside the flight instruments.

use sim3x_avionics::Command;
use sim3x_avionics::command::{Setting, TunerId};
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::settings::{
    Airways, ColourMode, DisplaySetup, MapOrientation, Shown, Side,
};
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::crew::Crew;
use super::{Shot, set_map, settings, show_page as page};
use crate::unit::Key;
use crate::unit::act::{MapAct, Nearest, Page, Tabs};

fn tab(crew: &mut Crew, on: Page, tabs: Tabs, tab: usize) {
    crew.unit.state.tabs.insert(tabs, tab);
    page(crew, on);
}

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

pub(super) const SHOTS: &[Shot] = &[
    ("20-map", |crew| page(crew, Page::Map)),
    ("20-map-near", |crew| zoom(crew, 3)),
    ("20-map-far", |crew| zoom(crew, -3)),
    ("20-map-every-airspace", |crew| {
        crew.unit.state.map.act(MapAct::Go(FIELD.moved(0.0, 14.0)));
        crew.unit.state.map.cursor = None;
        zoom(crew, -3);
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
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.unit.state.map.cursor = None;
        zoom(crew, 7);
    }),
    ("20-map-pointer", |crew| {
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.pass(0.5);
    }),
    ("20-map-measuring", |crew| {
        crew.unit.state.map.act(MapAct::Go(FIELD));
        crew.unit.state.map.act(MapAct::Measure);
        crew.unit.state.map.act(MapAct::Reference(FIELD));
        let airport = crew.flier.world.airport("KBRK").unwrap();
        crew.unit.state.map.cursor = Some(airport.point.at);
        crew.pass(0.5);
    }),
    ("20-map-north-up", |crew| {
        set_map(crew, |map| map.orientation = MapOrientation::NorthUp);
        crew.pass(0.5);
    }),
    ("20-map-everything-on", |crew| {
        set_map(crew, |map| {
            map.glide_ring = true;
            map.best_airport_line = true;
            map.plan_info = true;
            map.navaids.fixes = Shown::On;
            map.navaids.airways = Airways::Both;
            map.layers.terrain = true;
        });
        crew.pass(0.5);
    }),
    ("20-map-night-colours-right-side", |crew| {
        show(crew, |display| {
            display.map_colours = ColourMode::Night;
            display.split_side = Side::Right;
        });
    }),
    ("21-charts", |crew| page(crew, Page::Charts)),
    ("22-waypoint-tab-0", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 0)
    }),
    ("22-waypoint-tab-1", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 1)
    }),
    ("22-waypoint-tab-2", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 2)
    }),
    ("22-waypoint-tab-3", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 3)
    }),
    ("22-waypoint-tab-4", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 4)
    }),
    ("22-waypoint-tab-5", |crew| {
        tab(crew, Page::Waypoint, Tabs::Waypoint, 5)
    }),
    ("23-plan", |crew| page(crew, Page::Plan)),
    ("23-plan-packed", |crew| {
        tab(crew, Page::Plan, Tabs::Plan, 1)
    }),
    ("23-plan-empty", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Clear));
        page(crew, Page::Plan);
    }),
    ("23-plan-with-approach-and-descent", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Load {
            airport: "KTST".to_owned(),
            key: "R09".to_owned(),
            transition: Some("ALPHA".to_owned()),
            activate: false,
        }));
        let descent = VnavProfile {
            waypoint: "KTST".to_owned(),
            rate_fpm: 500.0,
            altitude_ft: 1_000.0,
            above_waypoint: true,
            before_nm: 3.0,
        };
        let descent = sim3x_avionics::command::VnavCommand::Set(Some(descent));
        crew.flier.send(Command::Vnav(descent));
        page(crew, Page::Plan);
    }),
    ("23-plan-direct-to", |crew| {
        let point = crew
            .flier
            .suite
            .fms
            .plan
            .points
            .last()
            .unwrap()
            .point
            .clone();
        let direct = PlanCommand::DirectTo(Box::new(point), None);
        crew.flier.send(Command::Plan(direct));
        page(crew, Page::Plan);
    }),
    ("23-plan-vectors-to-final", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Load {
            airport: "KTST".to_owned(),
            key: "R09".to_owned(),
            transition: None,
            activate: true,
        }));
        page(crew, Page::Plan);
    }),
    ("24-weather-tab-0", |crew| {
        tab(crew, Page::Weather, Tabs::Weather, 0)
    }),
    ("24-weather-tab-1", |crew| {
        tab(crew, Page::Weather, Tabs::Weather, 1)
    }),
    ("24-weather-tab-2", |crew| {
        tab(crew, Page::Weather, Tabs::Weather, 2)
    }),
    ("24-weather-tab-3", |crew| {
        tab(crew, Page::Weather, Tabs::Weather, 3)
    }),
    ("24-weather-none", |crew| {
        crew.flier.fault = |sensed| sensed.weather = None;
        page(crew, Page::Weather);
    }),
    ("25-terrain", |crew| page(crew, Page::Terrain)),
    ("25-terrain-low", |crew| {
        crew.flier.altitude_ft = 700.0;
        page(crew, Page::Terrain);
    }),
    ("25-terrain-no-satellites", |crew| {
        crew.flier.gps = false;
        page(crew, Page::Terrain);
    }),
    ("26-traffic", |crew| page(crew, Page::Traffic)),
    ("26-traffic-none-received", |crew| {
        crew.flier.fault = |sensed| sensed.traffic = None;
        page(crew, Page::Traffic);
    }),
    ("27-info-satellites", |crew| {
        tab(crew, Page::Info, Tabs::Info, 0)
    }),
    ("27-info-fields", |crew| {
        tab(crew, Page::Info, Tabs::Info, 1)
    }),
    ("28-engine", |crew| tab(crew, Page::Engine, Tabs::Engine, 0)),
    ("28-engine-fuel", |crew| {
        tab(crew, Page::Engine, Tabs::Engine, 1)
    }),
    ("29-checklists", |crew| page(crew, Page::Checklists)),
    ("30-nearest-airports", |crew| {
        nearest(crew, Nearest::Airport)
    }),
    ("30-nearest-weather", |crew| nearest(crew, Nearest::Weather)),
    ("30-nearest-vors", |crew| nearest(crew, Nearest::Vor)),
    ("30-nearest-beacons", |crew| nearest(crew, Nearest::Ndb)),
    ("30-nearest-fixes", |crew| nearest(crew, Nearest::Fix)),
    ("30-nearest-visual-points", |crew| {
        nearest(crew, Nearest::VisualPoint)
    }),
    ("30-nearest-user", |crew| nearest(crew, Nearest::User)),
    ("30-nearest-cities", |crew| nearest(crew, Nearest::City)),
    ("30-nearest-centres", |crew| nearest(crew, Nearest::Centre)),
    ("30-nearest-flight-service", |crew| {
        nearest(crew, Nearest::FlightService)
    }),
    ("30-nearest-airspace", |crew| {
        nearest(crew, Nearest::Airspace)
    }),
    ("31-tuned-from-nearest", |crew| {
        crew.key(Key::Nearest);
        let khz = sim3x_avionics::command::RadioCommand::Standby(TunerId::Com(0), 123_000);
        crew.flier.send(Command::Radio(khz));
        crew.pass(0.5);
    }),
];

fn nearest(crew: &mut Crew, of: Nearest) {
    page(crew, Page::Nearest(of));
}
