//! Changing a flight plan on the map.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, DraftAct, Page, PlanWindow, Popup, Tool};
use sim_glass::{Point, pt};
use sim3x_avionics::Command;
use sim3x_avionics::demo::point;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, StoredCommand};

fn idents(plan: &FlightPlan) -> Vec<&str> {
    plan.points.iter().map(|p| p.point.ident.as_str()).collect()
}

fn active(crew: &Crew) -> Vec<&str> {
    idents(&crew.flier.suite.fms.plan)
}

fn drafted(crew: &Crew) -> Vec<&str> {
    idents(&crew.unit.state.draft.as_ref().unwrap().plan)
}

/// Where a place is on the screen.
fn at(crew: &Crew, place: LatLon) -> Point {
    let map = crew.unit.projection.unwrap();
    map.project(place.lat_deg, place.lon_deg)
}

fn begun() -> Crew {
    begun_among(Vec::new())
}

/// Begins to change the active plan, `VPBRG` to `KTST`, with stations about it.
fn begun_among(others: Vec<NavPoint>) -> Crew {
    let mut crew = Crew::aboard();
    let near = |ident, course, nm| point(ident, PointKind::Vor, course, nm);
    crew.flier.world.more = vec![near("NORTH", 330.0, 3.5), near("SOUTH", 200.0, 6.0)];
    crew.flier.world.more.extend(others);
    crew.unit.state.show(Page::Plan);
    crew.key(Key::Menu);
    crew.tap(&Act::Draft(DraftAct::Begin));
    crew.look();
    assert_eq!(drafted(&crew), ["VPBRG", "KTST"]);
    crew
}

/// The middle of the leg to the field.
fn on_leg(crew: &Crew) -> Point {
    let points = &crew.flier.suite.fms.plan.points;
    let [a, b] = [&points[0], &points[1]].map(|p| at(crew, p.point.at));
    pt(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y))
}

fn place_of(crew: &Crew, ident: &str) -> Point {
    let found = crew.flier.world.more.iter().find(|p| p.ident == ident);
    at(crew, found.unwrap().at)
}

#[test]
fn a_waypoint_goes_into_the_leg_that_is_selected_once_it_is_saved() {
    let mut crew = begun();
    let leg = on_leg(&crew);
    crew.finger(&[leg]);
    assert_eq!(crew.lettered("Insert into VPBRG - KTST"), 1);
    let north = place_of(&crew, "NORTH");
    crew.finger(&[north]);
    assert_eq!(drafted(&crew), ["VPBRG", "NORTH", "KTST"]);
    // The plan that is flown is as it was until the change is saved.
    assert_eq!(active(&crew), ["VPBRG", "KTST"]);
    crew.tap(&Act::Draft(DraftAct::Save));
    assert_eq!(active(&crew), ["VPBRG", "NORTH", "KTST"]);
    assert_eq!((crew.unit.state.page, crew.top()), (Page::Plan, None));
}

#[test]
fn without_a_leg_a_waypoint_goes_to_the_end() {
    let mut crew = begun();
    let south = place_of(&crew, "SOUTH");
    crew.finger(&[south]);
    assert_eq!(drafted(&crew), ["VPBRG", "KTST", "SOUTH"]);
    // Giving up leaves everything as it was.
    crew.key(Key::Back);
    assert_eq!(active(&crew), ["VPBRG", "KTST"]);
    assert_eq!(crew.unit.state.page, Page::Plan);
}

#[test]
fn an_empty_place_becomes_a_user_waypoint_when_the_pilot_says_so() {
    let mut crew = begun();
    let before = crew.flier.suite.fms.user_points.len();
    let leg = on_leg(&crew);
    let empty = pt(leg.x + 10.0, leg.y + 90.0);
    crew.finger(&[empty]);
    assert!(matches!(crew.top(), Some(Popup::Confirm { .. })));
    crew.tap(&Act::Close);
    assert_eq!(drafted(&crew), ["VPBRG", "KTST"]);
    crew.finger(&[empty]);
    crew.tap_on(|act| matches!(act, Act::All(acts) if format!("{acts:?}").contains("Store(")));
    let points = &crew.flier.suite.fms.user_points;
    assert_eq!(points.len(), before + 1);
    let made = points.last().unwrap().ident.clone();
    assert_eq!(drafted(&crew), ["VPBRG", "KTST", &made]);
}

#[test]
fn a_leg_is_dragged_onto_a_waypoint() {
    let mut crew = begun();
    let (leg, north) = (on_leg(&crew), place_of(&crew, "NORTH"));
    let halfway = pt(f32::midpoint(leg.x, north.x), f32::midpoint(leg.y, north.y));
    crew.finger(&[leg, halfway, north]);
    assert_eq!(drafted(&crew), ["VPBRG", "NORTH", "KTST"]);
}

#[test]
fn a_leg_dragged_off_the_map_stays_where_it_was() {
    let mut crew = begun();
    let leg = on_leg(&crew);
    let off = pt(leg.x - 700.0, leg.y);
    crew.finger(&[leg, pt(leg.x - 100.0, leg.y), off]);
    assert_eq!(drafted(&crew), ["VPBRG", "KTST"]);
    assert_eq!(crew.top(), None);
}

#[test]
fn the_pilot_says_which_of_several_waypoints_at_a_place_is_meant() {
    let mut twin = point("TWIN", PointKind::Ndb, 200.0, 6.05);
    twin.khz = Some(332);
    let mut crew = begun_among(vec![twin]);
    let south = place_of(&crew, "SOUTH");
    crew.finger(&[south]);
    assert_eq!(drafted(&crew), ["VPBRG", "KTST"]);
    crew.tap_on(|act| matches!(act, Act::Draft(DraftAct::Insert(p)) if p.ident == "TWIN"));
    assert_eq!(drafted(&crew), ["VPBRG", "KTST", "TWIN"]);
}

#[test]
fn a_stored_plan_is_changed_on_the_map_and_shown_again() {
    let mut crew = Crew::aboard();
    let save = PlanCommand::Stored(StoredCommand::Save(None));
    crew.flier.send(Command::Plan(save));
    crew.flier.world.more = vec![point("SOUTH", PointKind::Vor, 200.0, 6.0)];
    crew.open(Popup::Tool(Tool::StoredPlans));
    crew.open(Popup::Plan(PlanWindow::Stored(0)));
    crew.key(Key::Menu);
    crew.tap(&Act::Draft(DraftAct::Begin));
    crew.look();
    let south = place_of(&crew, "SOUTH");
    crew.finger(&[south]);
    crew.tap(&Act::Draft(DraftAct::Save));
    let fms = &crew.flier.suite.fms;
    assert_eq!(idents(&fms.stored[0]), ["VPBRG", "KTST", "SOUTH"]);
    assert_eq!(active(&crew), ["VPBRG", "KTST"]);
    assert_eq!(crew.top(), Some(&Popup::Plan(PlanWindow::Stored(0))));
}
