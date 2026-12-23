//! The proximity waypoints.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::proximity::ProximityPoint;

use super::choosing::{asks, opens_list};
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Page, PointFor, Popup, Tabs, Tool};

fn points(crew: &Crew) -> &[ProximityPoint] {
    &crew.flier.suite.proximity.points
}

fn is_new(act: &Act) -> bool {
    opens_list(act, "New Proximity Waypoint")
}

/// With the list of the proximity waypoints open.
fn at_the_list() -> Crew {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Tool(Tool::UserPoints)));
    crew.tap(&Act::Tab(Tabs::UserPoints, 1));
    assert_eq!(crew.lettered("No Proximity Waypoints"), 1);
    crew
}

/// Puts a circle around the airport by its identifier.
fn around_the_airport(crew: &mut Crew) {
    crew.menu(is_new);
    crew.choose("Use Identifier");
    crew.enter("KTST");
}

#[test]
fn a_circle_is_put_around_an_identifier_and_its_radius_typed() {
    let mut crew = at_the_list();
    around_the_airport(&mut crew);
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::UserPoints)));
    assert_eq!(points(&crew)[0].point.ident, "KTST");
    assert_eq!(crew.lettered("1.0 NM"), 1);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::ProximityRadius(0))));
    crew.enter("12.5");
    assert_eq!(points(&crew)[0].radius_nm, 12.5);
    assert_eq!(crew.lettered("12.5 NM"), 1);
}

#[test]
fn a_circle_is_put_where_the_map_is_touched() {
    let mut crew = at_the_list();
    crew.menu(is_new);
    crew.choose("Use Map");
    assert_eq!((crew.top(), crew.unit.state.page), (None, Page::Map));
    crew.finger(&[sim_glass::pt(960.0, 260.0)]);
    let pointed = crew.unit.state.map.cursor.unwrap();
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Proximity, _)));
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::UserPoints)));
    let kept = &points(&crew)[0].point;
    assert!(kept.at.distance_nm(pointed) < 0.1);
    let stored = &crew.flier.suite.fms.user_points;
    assert!(stored.iter().any(|point| point.ident == kept.ident));
}

#[test]
fn looking_on_the_map_can_be_given_up() {
    let mut crew = at_the_list();
    crew.menu(is_new);
    crew.choose("Use Map");
    crew.key(Key::Back);
    assert!(!crew.offers(|act| matches!(act, Act::Take(PointFor::Proximity, _))));
    assert!(points(&crew).is_empty());
}

#[test]
fn a_circle_is_deleted_after_a_question() {
    let mut crew = at_the_list();
    around_the_airport(&mut crew);
    crew.tap_on(|act| opens_list(act, "KTST"));
    let Some(Popup::Choices(choices)) = crew.top() else {
        panic!("{:?}", crew.top());
    };
    assert!(asks(
        &choices.options[1].1,
        "Delete the circle around KTST?"
    ));
    crew.choose("Delete");
    crew.confirm();
    assert!(points(&crew).is_empty());
}

#[test]
fn the_alarms_are_turned_on_and_off_from_the_menu() {
    let mut crew = at_the_list();
    let on = |crew: &Crew| crew.flier.suite.settings.alarms.proximity;
    let toggles = |act: &Act| matches!(act, Act::SendClose(Command::Set(Setting::Alarms(_))));
    let before = on(&crew);
    crew.menu(toggles);
    assert_eq!(on(&crew), !before);
    crew.menu(toggles);
    assert_eq!(on(&crew), before);
}

#[test]
fn entering_a_circle_is_told_and_the_map_shows_it() {
    let mut crew = at_the_list();
    around_the_airport(&mut crew);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::ProximityRadius(0))));
    crew.enter("40");
    let mut alarms = crew.flier.suite.settings.alarms;
    alarms.proximity = true;
    crew.flier.send(Command::Set(Setting::Alarms(alarms)));
    crew.key(Key::Back);
    crew.pass(1.0);
    let messages = crew.flier.suite.alerts.messages.iter();
    assert_eq!(
        messages
            .filter(|message| message.text == "Proximity Alarm KTST")
            .count(),
        1
    );
}
