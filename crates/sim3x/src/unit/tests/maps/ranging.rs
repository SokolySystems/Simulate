//! The range of the map: as the crew sets it, and as the display chooses it.

use super::super::album::set_map;
use super::super::crew::Crew;
use super::super::drawn::{on_screen, projection};
use crate::unit::act::{Act, MapAct};
use crate::unit::state::RANGES_NM;
use sim_glass::Knob;
use sim3x_avionics::command::Command;
use sim3x_avionics::demo::{FIELD, FIELD_FT};
use sim3x_avionics::suite::fms::PlanCommand;

fn guided() -> Crew {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| map.auto_zoom = true);
    crew.pass(0.5);
    crew
}

fn zoom_out(crew: &mut Crew, times: usize) {
    for _ in 0..times {
        crew.tap(&Act::Map(MapAct::Zoom(-1)));
    }
}

fn range(crew: &Crew) -> usize {
    crew.unit.state.map.range
}

/// Puts the aircraft `nm` from the active waypoint.
fn go(crew: &mut Crew, nm: f64) {
    let to = crew.flier.suite.fms.leg.as_ref().unwrap().to.point.at;
    crew.flier.at = to.moved(270.0, nm);
    crew.pass(0.5);
}

/// Whether the active waypoint is on the map.
fn shows_waypoint(crew: &Crew) -> bool {
    let to = crew.flier.suite.fms.leg.as_ref().unwrap().to.point.at;
    let map = projection(crew);
    map.rect.contains(on_screen(&map, to))
}

#[test]
fn the_buttons_and_the_knob_change_how_much_ground_is_shown() {
    let mut crew = Crew::aboard();
    // What the width of the map spans on the ground.
    let spans = |crew: &Crew| {
        let map = projection(crew);
        f64::from(map.rect.w) * map.metres_per_pixel()
    };
    let start = spans(&crew);
    crew.tap(&Act::Map(MapAct::Zoom(1)));
    let less = spans(&crew);
    assert!(less < start);
    crew.tap(&Act::Map(MapAct::Zoom(-1)));
    crew.tap(&Act::Map(MapAct::Zoom(-1)));
    assert!(spans(&crew) > start);
    // Clockwise is in, unless it is reversed.
    for (reversed, detents) in [(false, -1), (true, 1)] {
        let mut crew = Crew::aboard();
        crew.flier.suite.settings.display.zoom_reversed = reversed;
        crew.turn(Knob::Right, true, detents);
        assert!(spans(&crew) > start, "reversed: {reversed}");
        crew.turn(Knob::Right, true, -2 * detents);
        assert!((spans(&crew) - less).abs() < 1.0, "reversed: {reversed}");
    }
}

#[test]
fn the_smallest_range_that_shows_the_waypoint_is_taken_as_it_nears() {
    let mut crew = guided();
    let mut was = RANGES_NM.len();
    for nm in [90.0, 40.0, 15.0, 6.0, 3.0] {
        go(&mut crew, nm);
        let now = range(&crew);
        assert!(shows_waypoint(&crew), "{nm} NM off at {}", RANGES_NM[now]);
        assert!(now < was, "{nm} NM off: {now} after {was}");
        was = now;
        // Two ranges closer it is off the map.
        let mut closer = guided();
        go(&mut closer, nm);
        for _ in 0..2 {
            closer.tap(&Act::Map(MapAct::Zoom(1)));
        }
        assert!(!shows_waypoint(&closer), "{nm} NM off");
    }
}

#[test]
fn a_range_the_crew_sets_holds_until_the_next_waypoint() {
    let mut crew = guided();
    let chosen = range(&crew);
    crew.tap(&Act::Map(MapAct::Zoom(-1)));
    crew.pass(3.0);
    assert_eq!(range(&crew), chosen + 1);
    crew.flier.send(Command::Plan(PlanCommand::ActivateLeg(1)));
    crew.unit.state.map.range = 0;
    crew.pass(0.5);
    assert!(shows_waypoint(&crew) && range(&crew) != 0);
}

#[test]
fn a_range_the_crew_sets_holds_until_an_alert() {
    let mut crew = guided();
    let chosen = range(&crew);
    zoom_out(&mut crew, 2);
    crew.pass(1.0);
    assert_eq!(range(&crew), chosen + 2);
    crew.flier.altitude_ft = 700.0;
    crew.flier.vs_fpm = -1_500.0;
    let mut waited = 0;
    while crew.flier.suite.hazards.terrain.is_none() {
        assert!(waited < 60, "no terrain alert");
        waited += 1;
        crew.pass(0.5);
    }
    crew.pass(0.1);
    assert!(range(&crew) <= chosen, "{} {chosen}", range(&crew));
}

#[test]
fn takeoff_ends_a_set_range_and_landing_shows_the_airport() {
    let mut crew = guided();
    crew.flier.at = FIELD.moved(180.0, 0.4);
    crew.flier.altitude_ft = FIELD_FT;
    crew.flier.fault = |sensed| sensed.on_ground = true;
    crew.pass(0.5);
    // Landed at the airport the plan ends at: close enough for its diagram.
    let diagram = RANGES_NM[range(&crew)];
    assert!((diagram - 0.2).abs() < 0.01, "{diagram}");
    zoom_out(&mut crew, 4);
    crew.pass(1.0);
    let set = range(&crew);
    assert!(RANGES_NM[set] > 1.0);
    crew.flier.fault = |_| {};
    crew.pass(0.5);
    assert_ne!(range(&crew), set);
    assert!(shows_waypoint(&crew));
}
