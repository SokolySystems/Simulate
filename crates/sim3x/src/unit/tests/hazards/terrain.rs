//! The terrain page.

use sim_glass::{Rgba8, Theme};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::navdata::Obstacle;
use sim3x_avionics::suite::settings::{CautionElevation, LookAhead, Sensitivity};

use super::super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Page, Popup};
use crate::unit::page::Bands;

fn on_page() -> Crew {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Terrain);
    crew.look();
    crew
}

/// Takes `value` for the row `name` of the open menu.
fn choose(crew: &mut Crew, name: &str, value: &str) {
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Choices(c)) if c.title == name));
    let Some(Popup::Choices(choices)) = crew.top().cloned() else {
        panic!("no choices");
    };
    let act = choices.options.iter().find(|(word, _)| word == value);
    crew.tap(&act.unwrap().1);
}

#[test]
fn the_menu_sets_what_the_avionics_warn_by() {
    let mut crew = on_page();
    crew.key(Key::Menu);
    choose(&mut crew, "Caution Elevation", "500ft Below");
    choose(&mut crew, "Look Ahead Time", "120 Seconds");
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Hazard(_))));
    choose(&mut crew, "Obstacles", "Low");
    choose(&mut crew, "Descent Rate", "Off");
    crew.key(Key::Back);
    crew.tap_on(
        |act| matches!(act, Act::Send(Command::Set(Setting::Hazards(s))) if !s.terrain.alerts),
    );
    let setup = crew.flier.suite.settings.hazards.terrain;
    assert_eq!(setup.caution, CautionElevation::Below500);
    assert_eq!(setup.look_ahead, LookAhead::Seconds120);
    let expected = [Sensitivity::High, Sensitivity::Low, Sensitivity::Off];
    assert_eq!(
        [setup.ground, setup.obstacles, setup.descent_rate],
        expected
    );
    assert!(!setup.alerts);
    crew.key(Key::Back);
    assert_eq!(crew.lettered("ALERTS INHIBITED"), 1);
}

#[test]
fn the_side_view_is_put_away_and_the_map_takes_its_place() {
    let mut crew = on_page();
    let small = crew.unit.projection.unwrap().rect.h;
    crew.key(Key::Menu);
    crew.tap_on(
        |act| matches!(act, Act::Send(Command::Set(Setting::Hazards(s))) if !s.terrain.profile),
    );
    assert!(crew.unit.projection.unwrap().rect.h > small * 1.5);
}

#[test]
fn the_colours_and_their_scale_follow_the_caution_elevation_and_the_ground() {
    let mut crew = on_page();
    let altitude = crew.flier.altitude_ft;
    let coloured = |crew: &Crew, below: f64| -> Option<Rgba8> {
        Bands::of(&crew.flier.suite)
            .unwrap()
            .colour(altitude - below)
    };
    assert_eq!(coloured(&crew, 50.0), Some(Theme::RED));
    assert!(coloured(&crew, 900.0).is_some() && coloured(&crew, 1_100.0).is_none());
    assert_eq!([crew.lettered("-100ft"), crew.lettered("-1000ft")], [1, 1]);
    crew.flier.suite.settings.hazards.terrain.caution = CautionElevation::Below500;
    crew.look();
    assert!(coloured(&crew, 900.0).is_none());
    assert_eq!(crew.lettered("-500ft"), 1);
    crew.flier.suite.sensed.on_ground = true;
    crew.look();
    assert_eq!([coloured(&crew, 50.0), coloured(&crew, -300.0)], [None; 2]);
    assert_eq!(coloured(&crew, -450.0), Some(Theme::RED));
    assert_eq!([crew.lettered("+400ft"), crew.lettered("-500ft")], [1, 0]);
}

#[test]
fn every_obstacle_is_lettered_with_its_heights_on_both_maps() {
    let mut crew = on_page();
    let at = crew.flier.at.moved(crew.flier.heading_true, 0.8);
    let obstacle = Obstacle {
        at,
        top_msl_ft: 1_234.0,
        height_ft: 321.0,
        lighted: true,
    };
    crew.unit.cache.around.obstacles = vec![obstacle];
    crew.look();
    assert_eq!(crew.lettered("1234(321)"), 1, "far below the aircraft too");
    let mut at_scale = |page, steps, nm| {
        crew.unit.state.show(page);
        crew.unit.state.map.zoom(steps);
        assert_eq!(crew.unit.state.map.scale_nm(), nm);
        // The display first asks its database what is about at this range.
        crew.look();
        crew.unit.cache.around.obstacles = vec![obstacle];
        crew.look();
        crew.lettered("1234(321)")
    };
    assert_eq!(at_scale(Page::Map, 0, 3.0), 1);
    assert_eq!(
        at_scale(Page::Map, -1, 5.0),
        0,
        "the map shows them up to 3"
    );
    assert_eq!(at_scale(Page::Terrain, -2, 12.0), 1);
    assert_eq!(at_scale(Page::Terrain, -1, 20.0), 0, "this page up to 12");
}
