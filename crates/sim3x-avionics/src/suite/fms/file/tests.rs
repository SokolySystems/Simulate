use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::super::command::PlanEdit;
use super::*;
use crate::demo::{World, point};
use crate::navdata::EmptyNavDb;

/// A plan as a planning program writes it.
const PLAN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- made on the ground -->
<flight-plan xmlns="http://example.org/FlightPlan/v1">
  <created>20261223T10:00:00Z</created>
  <waypoint-table>
    <waypoint><identifier>AAA</identifier><type>AIRPORT</type><country-code>K1</country-code>
      <lat>47.5</lat><lon>-122.25</lon><comment /></waypoint>
    <waypoint><identifier>lake</identifier><type>USER WAYPOINT</type><country-code/>
      <lat>47.8</lat><lon>-122.5</lon><comment>Cabin &amp; dock</comment></waypoint>
    <waypoint><identifier>BBB</identifier><type>VOR</type><lat>48.1</lat><lon>-122.9</lon></waypoint>
  </waypoint-table>
  <route><route-name>AAA/BBB</route-name><flight-plan-index>1</flight-plan-index>
    <route-point><waypoint-identifier>AAA</waypoint-identifier><waypoint-type>AIRPORT</waypoint-type></route-point>
    <route-point><waypoint-identifier>lake</waypoint-identifier><waypoint-type>USER WAYPOINT</waypoint-type></route-point>
    <route-point><waypoint-identifier>BBB</waypoint-identifier><waypoint-type>VOR</waypoint-type></route-point>
  </route>
</flight-plan>"#;

fn idents(plan: &FlightPlan) -> Vec<&str> {
    plan.points.iter().map(|p| p.point.ident.as_str()).collect()
}

#[test]
fn a_plan_of_another_program_is_read_with_its_user_waypoints() {
    let file = read_plan(PLAN, &EmptyNavDb).unwrap();
    assert_eq!(idents(&file.plan), ["AAA", "LAKE", "BBB"]);
    assert_eq!(file.plan.name.as_deref(), Some("AAA/BBB"));
    let kinds: Vec<PointKind> = file.plan.points.iter().map(|p| p.point.kind).collect();
    assert_eq!(kinds, [PointKind::Airport, PointKind::User, PointKind::Vor]);
    assert_eq!(file.points.len(), 1);
    assert_eq!(file.points[0].name, "Cabin & dock");
}

#[test]
fn a_plan_is_the_same_after_it_was_written_and_read() {
    let db = World::default();
    let airport = db.named("KTST", LatLon::new(0.0, 0.0)).remove(0);
    let mut cabin = point("CABIN", PointKind::User, 40.0, 12.0);
    cabin.name = String::from("<Lake> & \"dock\"");
    let mut plan = FlightPlan {
        name: Some(String::from("Fishing & back")),
        ..FlightPlan::default()
    };
    for (index, point) in [airport.clone(), cabin.clone(), airport]
        .into_iter()
        .enumerate()
    {
        plan.edit(PlanEdit::Insert(index, alloc::boxed::Box::new(point)), &db)
            .unwrap();
    }
    let text = write_plan(&plan);
    let file = read_plan(&text, &db).unwrap();
    assert_eq!(idents(&file.plan), ["KTST", "CABIN", "KTST"]);
    assert_eq!(file.plan.name, plan.name);
    // The field is the one of the database, with all that is known of it.
    assert_eq!(file.plan.points[0], plan.points[0]);
    assert_eq!(file.points.len(), 1);
    assert_eq!(file.points[0].name, cabin.name);
    assert!(file.points[0].at.distance_nm(cabin.at) < 0.001);
}

#[test]
fn waypoints_are_the_same_after_they_were_written_and_read() {
    let mut high = point("RIDGE", PointKind::User, 200.0, 30.0);
    high.elevation_ft = Some(4_321.0);
    high.symbol = UserSymbol::Tower;
    let low = point("DOCK 2", PointKind::User, 10.0, 3.0);
    let read = read_points(&write_points(&[high.clone(), low.clone()])).unwrap();
    assert_eq!(read.len(), 2);
    for (read, written) in read.iter().zip([&high, &low]) {
        assert_eq!(read.ident, written.ident);
        assert_eq!(read.symbol, written.symbol);
        assert!(read.at.distance_nm(written.at) < 0.001);
        let apart = read.elevation_ft.unwrap_or(-1.0) - written.elevation_ft.unwrap_or(-1.0);
        assert!(apart.abs() < 0.5, "{apart} ft");
    }
}

#[test]
fn every_symbol_is_known_again_by_its_name() {
    for symbol in UserSymbol::ALL {
        let mut there = point("HERE", PointKind::User, 10.0, 3.0);
        there.symbol = symbol;
        let read = read_points(&write_points(&[there])).unwrap();
        assert_eq!(read[0].symbol, symbol);
    }
}

#[test]
fn a_file_that_is_not_right_is_refused_whole() {
    let unreadable = [
        String::new(),
        String::from("KTST KFAR"),
        String::from("<gpx></gpx>"),
        String::from(PLAN.split_at(700).0),
        PLAN.replace("&amp;", "&nothing;"),
        PLAN.replace("</route>", "</road>"),
        String::from("<!DOCTYPE a [<!ENTITY b \"c\">]><flight-plan/>"),
        "<a>".repeat(5_000),
    ];
    for text in unreadable {
        let fault = read_plan(&text, &EmptyNavDb).unwrap_err();
        assert_eq!(fault, FileFault::Unreadable, "{:.60}", text);
    }
    let wrong = [
        PLAN.replace("47.8", "north"),
        PLAN.replace("47.8", "97.8"),
        PLAN.replace("47.8", "NaN"),
        PLAN.replace("<type>VOR</type>", "<type>PLANET</type>"),
        PLAN.replace("<waypoint-identifier>BBB", "<waypoint-identifier>CCC"),
    ];
    for text in wrong {
        let fault = read_plan(&text, &EmptyNavDb).unwrap_err();
        assert_eq!(fault, FileFault::BadWaypoint);
    }
    let empty = "<flight-plan><waypoint-table/><route/></flight-plan>";
    assert_eq!(read_plan(empty, &EmptyNavDb), Err(FileFault::Empty));
}

#[test]
fn a_plan_longer_than_a_plan_can_be_is_refused() {
    let step = "<route-point><waypoint-identifier>AAA</waypoint-identifier></route-point>";
    let long = PLAN.replace("</route>", &(step.repeat(298) + "</route>"));
    assert_eq!(read_plan(&long, &EmptyNavDb), Err(FileFault::TooLong));
    let full = PLAN.replace("</route>", &(step.repeat(297) + "</route>"));
    assert_eq!(
        read_plan(&full, &EmptyNavDb).unwrap().plan.points.len(),
        300
    );
}

#[test]
fn letters_of_any_script_do_no_harm() {
    let text = PLAN
        .replace("lake", "søen \u{1f6e9} 7")
        .replace("dock", "brygge \u{e5}");
    let file = read_plan(&text, &EmptyNavDb).unwrap();
    assert_eq!(idents(&file.plan), ["AAA", "SEN  7", "BBB"]);
    assert_eq!(
        vec![file.points[0].name.as_str()],
        ["Cabin & brygge \u{e5}"]
    );
}
