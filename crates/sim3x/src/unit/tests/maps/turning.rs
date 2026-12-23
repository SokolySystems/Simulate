//! Which way is up on the map.

use super::super::album::{set_map, show_page};
use super::super::crew::Crew;
use super::super::drawn::projection;
use crate::unit::act::{Act, MapAct, Page};
use crate::unit::state::RANGES_NM;
use sim3x_avionics::suite::settings::MapOrientation;

/// Whether north is up on the map.
fn north(crew: &Crew) -> bool {
    projection(crew).up_true_deg.abs() < 0.01
}

/// Takes the range that is `nm`.
fn range(crew: &mut Crew, nm: f64) {
    crew.unit.state.map.range = RANGES_NM.iter().position(|range| *range == nm).unwrap();
    crew.pass(0.5);
}

#[test]
fn north_is_up_above_the_range_that_is_set() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| {
        map.orientation = MapOrientation::TrackUp;
        map.north_up_above_nm = Some(12.0);
    });
    for (nm, expected) in [(3.0, false), (12.0, false), (20.0, true), (12.0, false)] {
        range(&mut crew, nm);
        assert_eq!(north(&crew), expected, "{nm} NM");
    }
}

#[test]
fn north_is_up_on_the_ground_if_the_crew_wants_it() {
    for wanted in [false, true] {
        let mut crew = Crew::aboard();
        set_map(&mut crew, |map| {
            map.orientation = MapOrientation::TrackUp;
            map.north_up_on_ground = wanted;
        });
        crew.pass(0.5);
        assert!(!north(&crew));
        crew.flier.fault = |sensed| sensed.on_ground = true;
        crew.pass(0.5);
        assert_eq!(north(&crew), wanted);
    }
}

#[test]
fn a_map_the_arrow_turned_north_stays_so_when_its_range_asks_for_north_too() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| {
        map.orientation = MapOrientation::TrackUp;
        map.north_up_above_nm = Some(12.0);
    });
    range(&mut crew, 3.0);
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(north(&crew));
    range(&mut crew, 20.0);
    assert!(north(&crew));
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(!north(&crew));
}

#[test]
fn an_orientation_the_crew_chooses_ends_what_the_arrow_did() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Map(MapAct::ToggleNorth));
    assert!(!north(&crew));
    for orientation in [MapOrientation::TrackUp, MapOrientation::CourseUp] {
        set_map(&mut crew, |map| map.orientation = orientation);
        crew.pass(0.5);
        assert!(!north(&crew), "{orientation:?}");
        crew.tap(&Act::Map(MapAct::ToggleNorth));
        assert!(north(&crew), "{orientation:?}");
    }
    set_map(&mut crew, |map| map.orientation = MapOrientation::NorthUp);
    crew.pass(0.5);
    assert!(north(&crew));
}

#[test]
fn a_chart_keeps_its_lettering_upright_and_offers_no_turn() {
    let mut crew = Crew::aboard();
    let turns = |act: &Act| *act == Act::Map(MapAct::ToggleNorth);
    set_map(&mut crew, |map| map.orientation = MapOrientation::TrackUp);
    crew.pass(0.5);
    assert!(!north(&crew) && crew.offers(turns));
    show_page(&mut crew, Page::Charts);
    assert!(north(&crew) && !crew.offers(turns));
}
