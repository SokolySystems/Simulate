//! Going direct: what the window opens on, and what is entered in it.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, Entry, KeyCap, Page, PlaceFor, PointFor, PointWindow, Popup, Tabs, TextFor, Tool,
};
use sim_glass::pt;
use sim3x_avionics::Command;
use sim3x_avionics::navdata::{PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::{LegKind, PlanCommand, PlanSource, UserCommand};

/// The identifier in the window, `None` when it is blank.
fn offered(crew: &Crew) -> Option<String> {
    assert_eq!(crew.top(), Some(&Popup::Direct));
    let direct = crew.unit.state.direct.as_ref();
    let flown = crew.flier.suite.fms.leg.as_ref().map(|leg| &leg.to.point);
    let point = direct.or(flown)?;
    assert!(crew.lettered(&point.ident) > 0);
    Some(point.ident.clone())
}

fn activates(act: &Act) -> bool {
    let direct = |act: &Act| matches!(act, Act::Send(Command::Plan(PlanCommand::DirectTo(..))));
    matches!(act, Act::All(acts) if acts.iter().any(direct))
}

fn stops(act: &Act) -> bool {
    matches!(act, Act::All(acts) if acts.contains(&Act::Send(Command::Plan(PlanCommand::Clear))))
}

#[test]
fn the_window_opens_on_the_active_waypoint_and_blank_without_one() {
    let mut crew = Crew::aboard();
    let active = crew.flier.suite.fms.leg.clone().unwrap().to.point.ident;
    crew.key(Key::DirectTo);
    assert_eq!(offered(&crew), Some(active));
    // Navigation stops from here too, and then there is nothing to offer.
    crew.tap_on(stops);
    assert_eq!((&crew.flier.suite.fms.leg, crew.top()), (&None, None));
    crew.key(Key::DirectTo);
    assert_eq!(offered(&crew), None);
    assert!(!crew.offers(activates));
}

#[test]
fn the_window_opens_on_what_the_pilot_is_looking_at() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    crew.tap(&Act::Enter(Entry::Point(PointFor::Look)));
    crew.enter("KIVY");
    crew.key(Key::DirectTo);
    assert_eq!(offered(&crew).as_deref(), Some("KIVY"));
    // What was offered once is not offered again on another page.
    crew.unit.state.show(Page::Info);
    crew.look();
    crew.key(Key::DirectTo);
    assert_ne!(offered(&crew).as_deref(), Some("KIVY"));
}

#[test]
fn the_pointer_on_the_map_chooses_where_to_go() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Map);
    crew.look();
    let map = crew.unit.projection.unwrap();
    let field = crew.unit.cache.airports[0].point.clone();
    let on_field = map.project(field.at.lat_deg, field.at.lon_deg);
    crew.finger(&[on_field]);
    crew.key(Key::DirectTo);
    assert_eq!(offered(&crew), Some(field.ident));
    crew.key(Key::Back);
    // Where there is nothing, a waypoint is made of the place.
    let bare = pt(on_field.x - 74.0, on_field.y - 33.0);
    let [lat, lon] = crew.unit.projection.unwrap().unproject(bare);
    crew.finger(&[bare]);
    crew.key(Key::DirectTo);
    let name = offered(&crew).unwrap();
    assert!(
        name.contains('N') && name.ends_with('W') && name.len() == 11,
        "{name}"
    );
    crew.tap_on(activates);
    let leg = crew.flier.suite.fms.leg.clone().unwrap();
    assert!(
        leg.to
            .point
            .at
            .distance_nm(sim3x_avionics::earth::LatLon::new(lat, lon))
            < 0.2
    );
    assert!(matches!(leg.kind, LegKind::DirectTo));
    // The flight resumes from the same window.
    crew.key(Key::DirectTo);
    let resume = Act::Send(Command::Plan(PlanCommand::CancelDirect));
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.contains(&resume)));
    let leg = crew.flier.suite.fms.leg.clone().unwrap();
    assert!(matches!(leg.kind, LegKind::Plan(_)));
}

#[test]
fn coordinates_are_entered_from_the_windows_menu() {
    let mut crew = Crew::aboard();
    crew.key(Key::DirectTo);
    crew.key(Key::Menu);
    let place = Entry::Place(PlaceFor::Direct);
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.contains(&Act::Enter(place.clone()))));
    // The present place stands there, and each figure typed replaces one of it.
    crew.enter("3845500");
    assert!(crew.unit.state.direct.is_some());
    let point = crew.unit.state.direct.clone().unwrap();
    assert!(
        (point.at.lat_deg - 38.758_333).abs() < 1e-5,
        "{:?}",
        point.at
    );
    // The longitude is the present one, but for what was flown while typing.
    let here = crew.flier.suite.sensed.gps.unwrap().at;
    assert!((point.at.lon_deg - here.lon_deg).abs() < 0.01);
    assert!(offered(&crew).unwrap().starts_with("3846N"));
    crew.tap_on(activates);
    assert_eq!(
        crew.flier.suite.fms.leg.clone().unwrap().to.point.at,
        point.at
    );
}

#[test]
fn a_place_off_the_earth_is_not_taken() {
    let mut crew = Crew::aboard();
    crew.key(Key::DirectTo);
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.len() == 2));
    crew.enter("3860000");
    assert_eq!(crew.unit.state.refused, Some("Minutes must be below 60"));
    // Two figures on, with the arrows, stands the first of the minutes.
    for _ in 0..8 {
        crew.tap(&Act::Key(KeyCap::Cursor(-1)));
    }
    crew.enter("9100000");
    assert_eq!(
        crew.unit.state.refused,
        Some("Latitude must not exceed 90°")
    );
    for _ in 0..8 {
        crew.tap(&Act::Key(KeyCap::Cursor(-1)));
    }
    crew.tap(&Act::Key(KeyCap::Type('S')));
    crew.enter("4500000");
    assert_eq!(crew.unit.state.direct.clone().unwrap().at.lat_deg, -45.0);
}

#[test]
fn the_best_airport_in_a_glide_stands_over_the_nearest() {
    let mut crew = Crew::aboard();
    crew.pass(12.0);
    let best = crew
        .flier
        .suite
        .glide
        .best
        .clone()
        .expect("an airport in reach");
    crew.key(Key::DirectTo);
    crew.tap(&Act::Enter(Entry::Point(PointFor::Direct)));
    crew.tap(&Act::Open(Popup::Find(PointFor::Direct)));
    crew.tap(&Act::Tab(Tabs::Find, 1));
    assert_eq!(crew.lettered("Best Glide Airport"), 1);
    crew.tap(&Act::Take(PointFor::Direct, Box::new(best.clone())));
    assert_eq!(offered(&crew), Some(best.ident));
}

#[test]
fn the_approach_of_another_airport_is_reached_from_the_window() {
    let mut crew = Crew::aboard();
    crew.key(Key::DirectTo);
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Procedures { .. })));
    let what = PointFor::Procedures(ProcedureKind::Approach);
    crew.tap(&Act::Enter(Entry::Point(what)));
    // A radio station has no procedures.
    crew.enter("ELM");
    assert_eq!(crew.unit.state.refused, Some("No matches found"));
    for _ in 0..3 {
        crew.tap(&Act::Key(KeyCap::Backspace));
    }
    crew.enter("KFAR");
    let shown = matches!(crew.top(), Some(Popup::Procedures { airport, .. }) if airport == "KFAR");
    assert!(shown, "{:?}", crew.top());
}

#[test]
fn a_procedure_is_loaded_with_the_external_source_only() {
    let mut crew = Crew::aboard();
    let internal = PlanCommand::Source(PlanSource::Internal);
    crew.flier.send(Command::Plan(internal));
    let one = Popup::Procedure {
        airport: "KTST".to_owned(),
        key: "I09".to_owned(),
    };
    crew.open(one);
    let loads = |act: &Act| {
        let load = |act: &Act| matches!(act, Act::Send(Command::Plan(PlanCommand::Load { .. })));
        matches!(act, Act::All(acts) if acts.iter().any(load))
    };
    assert!(!crew.offers(loads));
    assert_eq!(crew.lettered("Set FPL Source to External"), 1);
    // The Direct-To window has the source as the plan's page has it.
    crew.key(Key::DirectTo);
    crew.tap(&Act::Send(Command::Plan(PlanCommand::Source(
        PlanSource::Navigator,
    ))));
    crew.open(Popup::Procedure {
        airport: "KTST".to_owned(),
        key: "I09".to_owned(),
    });
    assert!(crew.offers(loads));
}

/// Touches the map beside the aircraft and the button with the place.
pub(super) fn marked(crew: &mut Crew) -> String {
    crew.unit.state.show(Page::Map);
    crew.look();
    let map = crew.unit.projection.unwrap();
    let middle = map.rect.centre();
    crew.finger(&[pt(middle.x + 57.0, middle.y + 83.0)]);
    let store = |act: &Act| {
        matches!(
            act,
            Act::Send(Command::Plan(PlanCommand::User(UserCommand::Store(_))))
        )
    };
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.iter().any(store)));
    let Some(Popup::Point(PointWindow::User(ident))) = crew.top().cloned() else {
        panic!("the window of the new waypoint, not {:?}", crew.top());
    };
    ident
}

#[test]
fn a_waypoint_made_on_the_map_is_named_and_moved_in_its_window() {
    let mut crew = Crew::aboard();
    let taken = marked(&mut crew);
    let ident = marked(&mut crew);
    assert_ne!(ident, taken);
    let rename = |ident: &str| Act::Enter(Entry::Text(TextFor::UserName(ident.into())));
    crew.tap(&rename(&ident));
    crew.enter(&taken);
    assert_eq!(crew.unit.state.refused, Some("Waypoint already exists"));
    crew.key(Key::Back);
    crew.tap(&rename(&ident));
    crew.enter("LAKE");
    let window = Popup::Point(PointWindow::User("LAKE".to_owned()));
    assert_eq!(crew.top(), Some(&window));
    crew.tap(&Act::Enter(Entry::UserAltitude("LAKE".into())));
    crew.enter("850");
    crew.tap(&Act::Enter(Entry::Place(PlaceFor::User("LAKE".into()))));
    crew.enter("3930000");
    crew.tap(&Act::Open(Popup::Point(PointWindow::Symbols(
        "LAKE".to_owned(),
    ))));
    crew.tap_on(|act| match act {
        Act::All(acts) => format!("{acts:?}").contains("symbol: Fuel"),
        _ => false,
    });
    assert_eq!(crew.top(), Some(&window));
    let points = &crew.flier.suite.fms.user_points;
    let lake = points.iter().find(|p| p.ident == "LAKE").unwrap();
    assert_eq!((lake.elevation_ft, lake.at.lat_deg), (Some(850.0), 39.5));
    assert_eq!(lake.symbol, sim3x_avionics::navdata::UserSymbol::Fuel);
    assert!(points.iter().all(|p| p.ident != ident));
}

#[test]
fn deleting_a_waypoint_is_asked_about_and_its_page_goes_on_without_it() {
    let mut crew = Crew::aboard();
    let ident = marked(&mut crew);
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    crew.tap(&Act::Enter(Entry::Point(PointFor::Look)));
    crew.enter(&ident);
    crew.key(Key::Menu);
    let before = crew.flier.suite.fms.user_points.len();
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Confirm { .. })));
    assert_eq!(crew.flier.suite.fms.user_points.len(), before);
    crew.tap_on(|act| matches!(act, Act::All(acts) if format!("{acts:?}").contains("Delete(")));
    assert_eq!(crew.flier.suite.fms.user_points.len(), before - 1);
    assert_ne!(
        crew.unit.state.subject(&crew.flier.suite).unwrap().ident,
        ident
    );
}

#[test]
fn the_present_position_is_marked_after_a_question() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Info);
    crew.look();
    let before = crew.flier.suite.fms.user_points.len();
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Confirm { .. })));
    assert_eq!(crew.flier.suite.fms.user_points.len(), before);
    crew.tap_on(|act| matches!(act, Act::All(acts) if format!("{acts:?}").contains("Store(")));
    let point = crew.flier.suite.fms.user_points.last().unwrap();
    let here = crew.flier.suite.sensed.gps.unwrap().at;
    assert!(point.at.distance_nm(here) < 0.2 && point.kind == PointKind::User);
    assert!(matches!(
        crew.top(),
        Some(Popup::Point(PointWindow::User(_)))
    ));
    crew.key(Key::Back);
    assert_eq!(crew.top(), None);
    // The list of them leads to the same window.
    crew.open(Popup::Tool(Tool::UserPoints));
    assert!(crew.lettered("USR") > 0);
}
