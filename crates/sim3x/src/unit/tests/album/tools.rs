//! The logs, weight and balance, proximity waypoints, the information page and messages.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::PointKind;
use sim3x_avionics::suite::load::LoadCommand;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::track::{TrackCommand, TrackPart};
use sim3x_avionics::suite::proximity::ProximityCommand;
use sim3x_avionics::suite::receiver::GpsCommand;
use sim3x_avionics::suite::settings::{MapOrientation, TrackColour, TrackVector};

use super::super::crew::Crew;
use super::{Shot, set_map, settings};
use crate::unit::Key;
use crate::unit::act::{MapAct, Page, PointFor, Popup, SavePart, Setup, Tabs, Tool};

fn tool(crew: &mut Crew, tool: Tool) {
    crew.open(Popup::Tool(tool));
    crew.pass(0.1);
}

/// Opens a tool, and its menu over it.
fn menu(crew: &mut Crew, over: Tool) {
    tool(crew, over);
    crew.key(Key::Menu);
}

fn track(crew: &mut Crew, command: TrackCommand) {
    crew.flier.send(Command::Log(LogCommand::Track(command)));
}

/// Flies round a corner, lands, and flies on after a rest.
fn fly_twice(crew: &mut Crew) {
    let turning = |flier: &mut Flier, bank: f64, seconds: f64| {
        flier.hands = Some([bank, 2.0]);
        flier.fly(seconds);
    };
    crew.flier.trim_for(105.0);
    turning(&mut crew.flier, 0.0, 200.0);
    turning(&mut crew.flier, 18.0, 25.0);
    turning(&mut crew.flier, 0.0, 200.0);
    turning(&mut crew.flier, -18.0, 40.0);
    turning(&mut crew.flier, 0.0, 120.0);
    crew.flier.fault = |sensed| sensed.engine.rpm = Some(0.0);
    crew.flier.fly(620.0);
    crew.flier.fault = |_| {};
    turning(&mut crew.flier, 20.0, 30.0);
    turning(&mut crew.flier, 0.0, 150.0);
    crew.pass(0.5);
}

/// Saves the flown track, magenta and shown.
fn save_a_track(crew: &mut Crew) {
    fly_twice(crew);
    track(crew, TrackCommand::Save(TrackPart::Flight(1)));
    track(crew, TrackCommand::Rename(0, "BAY TOUR".to_owned()));
    track(crew, TrackCommand::Colour(0, TrackColour::Magenta));
    track(crew, TrackCommand::Show(0, true));
}

/// Puts circles around the first two points of the plan.
fn add_circles(crew: &mut Crew) {
    let plan = &crew.flier.suite.fms.plan;
    let points: Vec<_> = plan.points.iter().map(|p| p.point.clone()).collect();
    for (index, (point, nm)) in points.into_iter().zip([2.5, 6.0]).enumerate() {
        let add = ProximityCommand::Add(Box::new(point));
        crew.flier.send(Command::Proximity(add));
        let radius = ProximityCommand::Radius(index, nm);
        crew.flier.send(Command::Proximity(radius));
    }
    crew.pass(0.2);
}

fn load(crew: &mut Crew, commands: &[LoadCommand]) {
    for command in commands {
        crew.flier.send(Command::Load(*command));
    }
    tool(crew, Tool::WeightBalance);
}

fn map(crew: &mut Crew, steps: i32) {
    set_map(crew, |map| map.orientation = MapOrientation::NorthUp);
    crew.unit.state.show(Page::Map);
    crew.unit.state.map.act(MapAct::Zoom(steps));
    crew.pass(0.5);
}

fn vector(crew: &mut Crew, vector: TrackVector) {
    let mut track = settings(crew).track;
    track.vector = vector;
    crew.flier.send(Command::Set(Setting::Track(track)));
    map(crew, 1);
}

fn info(crew: &mut Crew) {
    crew.unit.state.show(Page::Info);
    crew.unit.state.tabs.insert(Tabs::Info, 0);
    crew.pass(1.0);
}

pub(super) const SHOTS: &[Shot] = &[
    ("50-flight-log", |crew| {
        fly_twice(crew);
        tool(crew, Tool::FlightLog);
    }),
    ("50-flight-log-menu", |crew| {
        fly_twice(crew);
        menu(crew, Tool::FlightLog);
    }),
    ("50-flight-map", |crew| {
        fly_twice(crew);
        tool(crew, Tool::FlightMap(1, 0));
    }),
    ("50-flight-map-under-way", |crew| {
        fly_twice(crew);
        tool(crew, Tool::FlightMap(0, 0));
    }),
    ("51-track-log", |crew| {
        save_a_track(crew);
        tool(crew, Tool::TrackLog);
    }),
    ("51-track-log-menu", |crew| {
        save_a_track(crew);
        menu(crew, Tool::TrackLog);
    }),
    ("51-save-track-dates", |crew| {
        save_a_track(crew);
        crew.open(Popup::Tool(Tool::SaveTrack(SavePart::Entire)));
        crew.set("Track", "Selected Dates");
    }),
    ("51-save-track-flight", |crew| {
        save_a_track(crew);
        tool(crew, Tool::SaveTrack(SavePart::Flight(1)));
    }),
    ("51-saved-track", |crew| {
        save_a_track(crew);
        tool(crew, Tool::SavedTrack(0));
    }),
    ("51-tracks-on-the-map", |crew| {
        save_a_track(crew);
        track(crew, TrackCommand::Clear);
        crew.pass(60.0);
        map(crew, -1);
    }),
    ("51-track-setup", |crew| {
        crew.unit.state.tabs.insert(Tabs::MapSetup, 2);
        crew.open(Popup::Setup(Setup::Map));
    }),
    ("51-vector-by-time", |crew| {
        vector(crew, TrackVector::Time(300));
    }),
    ("51-vector-by-distance", |crew| {
        vector(crew, TrackVector::Distance(5.0));
    }),
    ("52-balance", |crew| {
        load(crew, &[LoadCommand::Station(0, 340.0)]);
    }),
    ("52-balance-by-moment", |crew| {
        load(crew, &[LoadCommand::ByMoment(true)]);
    }),
    ("52-balance-full-screen", |crew| {
        crew.hold(Key::Back);
        load(crew, &[LoadCommand::ByMoment(true)]);
    }),
    ("52-balance-out-of-range", |crew| {
        load(
            crew,
            &[
                LoadCommand::Station(0, 340.0),
                LoadCommand::Station(1, 900.0),
            ],
        );
    }),
    ("52-balance-kilograms", |crew| {
        let mut units = settings(crew).units;
        units.kilograms = true;
        crew.flier.send(Command::Set(Setting::Units(units)));
        load(crew, &[LoadCommand::Station(1, 850.0)]);
    }),
    ("52-balance-menu", |crew| menu(crew, Tool::WeightBalance)),
    ("53-proximity", |crew| {
        add_circles(crew);
        crew.unit.state.tabs.insert(Tabs::UserPoints, 1);
        tool(crew, Tool::UserPoints);
    }),
    ("53-proximity-menu", |crew| {
        add_circles(crew);
        crew.unit.state.tabs.insert(Tabs::UserPoints, 1);
        menu(crew, Tool::UserPoints);
    }),
    ("53-circles-on-the-map", |crew| {
        add_circles(crew);
        map(crew, 0);
        let circle = &crew.flier.suite.proximity.points[0];
        crew.unit.state.map.act(MapAct::Go(circle.point.at));
        crew.unit.state.map.cursor = None;
    }),
    ("53-picking-on-the-map", |crew| {
        crew.unit
            .state
            .pick(PointFor::Proximity, &crew.flier.suite.clone());
        crew.pass(0.2);
        crew.finger(&[sim_glass::pt(960.0, 260.0)]);
    }),
    ("54-info-searching", |crew| {
        crew.flier.fault = |sensed| {
            sensed.gps = None;
            for satellite in &mut sensed.satellites {
                satellite.used = false;
                if satellite.elevation_deg < 35.0 {
                    satellite.signal = 0.0;
                }
            }
        };
        crew.pass(0.5);
        let place = GpsCommand::Location(LatLon::new(39.0, -75.5));
        crew.flier.send(Command::Gps(place));
        info(crew);
    }),
    ("54-info-from-a-vor", |crew| {
        crew.unit.state.landmark = Some(PointKind::Vor);
        info(crew);
    }),
    ("54-marked", |crew| {
        info(crew);
        crew.key(Key::Menu);
        crew.tap_on(|act| super::super::choosing::asks(act, "Store a waypoint"));
        crew.confirm();
    }),
    ("55-messages", |crew| {
        crew.flier.fault = |sensed| {
            sensed.demonstration = true;
            sensed.gps = None;
        };
        add_circles(crew);
        crew.pass(2.0);
        crew.open(Popup::Messages);
    }),
];
