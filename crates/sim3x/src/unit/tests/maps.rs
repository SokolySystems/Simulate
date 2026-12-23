//! The map under a finger.

mod ahead;
mod lettering;
mod lost;
mod marks;
mod pointing;
mod ranging;
mod reaching;
mod setting_up;
mod turning;

use sim_glass::{TouchPhase, pt};

use super::album::set_map;
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, MapAct, Page, PointFor};
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::fms::{PlanCommand, UserCommand};
use sim3x_avionics::suite::settings::{Inset, MapOrientation};

#[test]
fn a_drag_pans_the_map_with_the_finger_and_back_follows_again() {
    let mut crew = Crew::aboard();
    let map = crew.unit.projection.unwrap();
    let from = pt(960.0, 300.0);
    let [lat, lon] = map.unproject(from);
    let places = [from, pt(980.0, 320.0), pt(1_010.0, 380.0)];
    crew.finger(&places);
    let map = crew.unit.projection.unwrap();
    let now = map.project(lat, lon);
    let [_, _, last] = places;
    // The first few pixels only tell a drag from a tap.
    assert!(
        (now.x - last.x).abs() < 14.0 && (now.y - last.y).abs() < 14.0,
        "{now:?}"
    );
    assert!(crew.offers(|act| *act == Act::Map(MapAct::Recentre)));
    crew.key(Key::Back);
    assert_eq!(crew.unit.state.map.centre, None);
}

#[test]
fn two_fingers_zoom() {
    let mut crew = Crew::aboard();
    let range = crew.unit.state.map.range_nm();
    crew.touch(0, TouchPhase::Down, pt(950.0, 300.0));
    crew.touch(1, TouchPhase::Down, pt(1_050.0, 300.0));
    for spread in [20.0, 60.0, 110.0] {
        crew.touch(0, TouchPhase::Move, pt(950.0 - spread, 300.0));
        crew.touch(1, TouchPhase::Move, pt(1_050.0 + spread, 300.0));
    }
    crew.touch(0, TouchPhase::Up, pt(840.0, 300.0));
    crew.touch(1, TouchPhase::Up, pt(1_160.0, 300.0));
    assert!(crew.unit.state.map.range_nm() < range);
}

#[test]
fn touching_a_symbol_names_it_and_leads_to_its_page() {
    let mut crew = Crew::aboard();
    let map = crew.unit.projection.unwrap();
    let waypoint = crew.flier.suite.fms.plan.points[0].point.clone();
    crew.finger(&[map.project(waypoint.at.lat_deg, waypoint.at.lon_deg)]);
    crew.tap(&Act::Take(PointFor::Look, Box::new(waypoint.clone())));
    assert_eq!(crew.unit.state.page, Page::Waypoint);
    assert_eq!(crew.unit.state.looked_up, Some(waypoint));
}

#[test]
fn touching_the_elevation_stores_a_waypoint_there() {
    let mut crew = Crew::aboard();
    crew.finger(&[pt(900.0, 250.0)]);
    let at = crew.unit.state.map.cursor.unwrap();
    let stores = |act: &Act| match act {
        Act::Send(Command::Plan(PlanCommand::User(UserCommand::Store(_)))) => true,
        Act::All(acts) => acts.iter().any(|act| {
            matches!(
                act,
                Act::Send(Command::Plan(PlanCommand::User(UserCommand::Store(_))))
            )
        }),
        _ => false,
    };
    crew.tap_on(stores);
    let stored = crew.flier.suite.fms.user_points.last().unwrap();
    assert!(stored.at.distance_nm(at) < 0.01);
}

#[test]
fn the_arrow_turns_the_map_north_and_back() {
    let mut crew = Crew::aboard();
    let up = |crew: &Crew| crew.unit.projection.unwrap().up_true_deg;
    // North is up until the crew wants it otherwise; the arrow then turns to the track.
    assert!(up(&crew).abs() < 0.01);
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(up(&crew) > 1.0);
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    set_map(&mut crew, |map| map.orientation = MapOrientation::TrackUp);
    crew.pass(0.5);
    assert!(up(&crew) > 1.0);
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(up(&crew).abs() < 0.01);
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(up(&crew) > 1.0);
}

#[test]
fn the_windows_beside_the_compass_open_their_pages() {
    let mut crew = Crew::aboard();
    crew.hold(Key::Back);
    let pages = [
        (Inset::Map, Page::Map),
        (Inset::Traffic, Page::Traffic),
        (Inset::FlightPlan, Page::Plan),
    ];
    for (inset, page) in pages {
        crew.unit.state.split = false;
        crew.flier.suite.settings.pfd.insets = [Inset::GMeter, inset];
        crew.look();
        crew.tap(&Act::Show(page));
        assert_eq!((crew.unit.state.page, crew.unit.state.split), (page, true));
    }
    crew.unit.state.split = false;
    crew.flier.suite.settings.pfd.insets = [Inset::Map, Inset::NearestAirports];
    crew.look();
    assert_eq!(crew.frame().sheets[1].maps.len(), 1);
    let range = crew.unit.state.inset_range[0];
    crew.tap(&Act::ZoomInset(0, 1));
    assert_eq!(crew.unit.state.inset_range[0], range - 1);
}

#[test]
fn the_ground_ahead_is_asked_of_a_host_that_can_draw_it() {
    let mut crew = Crew::aboard();
    let asked = |crew: &Crew| crew.frame().sheets[0].maps.len();
    assert_eq!(asked(&crew), 0);
    crew.unit.set_terrain(true);
    crew.look();
    assert_eq!(asked(&crew), 1);
    crew.flier.suite.settings.pfd.synthetic_vision = false;
    crew.look();
    assert_eq!(asked(&crew), 0);
}

#[test]
fn the_busiest_rain_is_drawn_whole() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Weather);
    crew.pass(1.0);
    let drawn = crew.scene_bytes();
    let map = crew.unit.projection.unwrap();
    let [north, west] = map.unproject(pt(map.rect.x, map.rect.y));
    let weather = crew.flier.suite.sensed.weather.as_mut().unwrap();
    let rain = weather.regional.newest.as_mut().unwrap();
    // No two neighbours alike, so that no two can be joined, all of it on the screen.
    let side = 80_u16;
    rain.columns = side;
    rain.levels = (0..side * side)
        .map(|cell| if cell % 2 == 0 { 1 } else { 5 })
        .collect();
    let middle = map.unproject(map.rect.centre());
    let reach = (north - middle[0]).abs().min((west - middle[1]).abs()) / 2.0;
    rain.cell_lat_deg = reach / f64::from(side);
    rain.cell_lon_deg = reach / f64::from(side);
    rain.south_west = sim3x_avionics::earth::LatLon::new(middle[0], middle[1]);
    let cells = rain.levels.len();
    crew.look();
    // A patch is four corners of two four-byte numbers each.
    assert!(crew.scene_bytes() - drawn > cells * 32);
}

#[test]
fn an_airport_flown_to_is_lettered_once() {
    let mut crew = Crew::aboard();
    let around = &crew.unit.cache.around.marks;
    let airport = around.iter().find(|mark| mark.point.ident == "KABL");
    let direct = PlanCommand::DirectTo(Box::new(airport.unwrap().point.clone()), None);
    crew.flier.send(Command::Plan(direct));
    crew.pass(0.1);
    // Once on the map, and once in the data bar as where the leg leads.
    assert_eq!(crew.lettered("KABL"), 2);
}
