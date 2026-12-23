//! What airports, navaids, airspaces and other aircraft are marked with.

use sim_glass::{Point, Rgba8, Theme, pt};

use super::super::album::set_map;
use super::super::crew::Crew;
use super::super::drawn::{on_screen, projection};
use super::super::ink::Ink;
use crate::unit::act::MapAct;
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Airspace, AirspaceClass, NavDb};
use sim3x_avionics::suite::settings::{MapType, Shown};

const TOWERED: Rgba8 = Rgba8::rgb(72, 118, 188);
const UNTOWERED: Rgba8 = Rgba8::rgb(158, 112, 180);
const VISUAL: Rgba8 = Rgba8::rgb(124, 92, 78);

/// Looks at the place of `ident` from close by, where nothing crowds it.
fn look_at(crew: &mut Crew, ident: &str) -> Point {
    let everywhere = [FIELD.moved(225.0, 90.0), FIELD.moved(45.0, 90.0)];
    let world = &crew.flier.world;
    let airports = world.airport_marks(everywhere, 99).into_iter();
    let stations = world.navaid_marks(everywhere, 99).into_iter();
    let known = airports.map(|mark| mark.point);
    let mut known = known.chain(stations.map(|mark| mark.point));
    let place = known.find(|point| point.ident == ident).unwrap().at;
    crew.unit.state.map.act(MapAct::Go(place));
    crew.unit.state.map.cursor = None;
    crew.pass(0.5);
    on_screen(&projection(crew), place)
}

fn apart(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The colours of the fills round the place of `ident` and the letters on it.
fn mark(crew: &mut Crew, ident: &str) -> (Vec<Rgba8>, Vec<String>) {
    let at = look_at(crew, ident);
    let ink = Ink::of(crew.frame());
    let fills = ink.fills.iter().filter(|fill| apart(fill.at, at) < 1.0);
    let words = ink.words.iter().filter(|word| apart(word.at, at) < 1.0);
    (
        fills.map(|fill| fill.colour).collect(),
        words.map(|word| word.text.clone()).collect(),
    )
}

/// The country with every kind of airport and station, and nothing else on the map.
fn country() -> Crew {
    let mut crew = Crew::aboard();
    crew.flier.world.airspaces.clear();
    set_map(&mut crew, |map| {
        map.airports.runway_extensions = Shown::Off;
        map.layers.traffic = false;
        map.layers.weather = false;
    });
    crew.pass(0.5);
    crew
}

#[test]
fn an_airport_is_marked_by_its_tower_its_runway_and_who_may_use_it() {
    let mut crew = country();
    let (fills, words) = mark(&mut crew, "KELM");
    assert!(fills.contains(&TOWERED) && words.is_empty());
    let (fills, words) = mark(&mut crew, "KABL");
    assert!(fills.contains(&UNTOWERED) && words.is_empty());
    // A soft runway leaves the middle open.
    let (fills, _) = mark(&mut crew, "KDUN");
    assert!(!fills.contains(&UNTOWERED), "{fills:?}");
    for (ident, letter) in [("KFOR", "R"), ("KHAL", "R"), ("XH1", "H")] {
        assert_eq!(mark(&mut crew, ident).1, [letter], "{ident}");
    }
    let (fills, words) = mark(&mut crew, "XU1");
    assert!(fills.contains(&UNTOWERED) && words.is_empty());
}

#[test]
fn services_show_as_ticks_whatever_the_length_of_the_runway() {
    let mut crew = country();
    // The ticks are lines of the airport's colour through its middle.
    let ticks = |crew: &mut Crew, ident: &str| {
        let at = look_at(crew, ident);
        let ink = Ink::of(crew.frame());
        let lines = ink.lines_of(UNTOWERED);
        let lines = lines.filter(|line| line.points.len() == 2);
        let through = lines.filter(|line| {
            let [a, b] = [line.points[0], line.points[1]];
            apart(pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), at) < 1.0
        });
        through.count()
    };
    assert_eq!(ticks(&mut crew, "KDUN"), 2);
    // No fuel is sold here.
    assert_eq!(ticks(&mut crew, "KBRK"), 0);
}

#[test]
fn an_ifr_map_marks_airports_by_their_approaches() {
    let mut crew = country();
    set_map(&mut crew, |map| map.map_type = MapType::Ifr);
    crew.pass(0.5);
    let everywhere = [FIELD.moved(225.0, 90.0), FIELD.moved(45.0, 90.0)];
    let marks = crew.flier.world.airport_marks(everywhere, 99);
    let equipped = marks
        .iter()
        .find(|mark| mark.instrument && !mark.usage.is_restricted());
    let other = marks
        .iter()
        .find(|mark| !mark.instrument && !mark.usage.is_restricted());
    let (Some(equipped), Some(other)) = (equipped, other) else {
        panic!("{marks:?}");
    };
    assert!(mark(&mut crew, &equipped.point.ident).0.contains(&TOWERED));
    let (fills, _) = mark(&mut crew, &other.point.ident);
    assert!(fills.contains(&VISUAL), "{}", other.point.ident);
}

#[test]
fn every_kind_of_station_has_a_symbol_of_its_own() {
    let mut crew = country();
    // Close enough to tell a station from the airport beside it.
    crew.unit.state.map.zoom(2);
    let stations = ["ELM", "COL", "TSV", "GRA", "XMI", "FD"];
    let drawn = stations.map(|ident| {
        let at = look_at(&mut crew, ident);
        let ink = Ink::of(crew.frame());
        let fills = ink.fills.iter().filter(|fill| apart(fill.at, at) < 12.0);
        let fills = fills.map(|fill| (fill.corners, fill.colour));
        let lines = ink.lines.iter();
        let lines = lines.filter(|line| line.points.iter().all(|p| apart(*p, at) < 12.0));
        let lines = lines.map(|line| (line.points.len(), line.colour));
        (fills.collect::<Vec<_>>(), lines.collect::<Vec<_>>())
    });
    for (index, one) in drawn.iter().enumerate() {
        assert!(!drawn[..index].contains(one), "{stations:?}: {drawn:?}");
    }
}

#[test]
fn airspace_far_above_or_below_is_faint_unless_the_crew_wants_it_plain() {
    let mut crew = Crew::aboard();
    let area = |floor_ft, ceiling_ft, centre: LatLon| Airspace {
        name: "TEST".to_owned(),
        class: AirspaceClass::C,
        floor_ft,
        ceiling_ft,
        agency: None,
        outline: (0..36)
            .map(|side| centre.moved(f64::from(side) * 10.0, 4.0))
            .collect(),
    };
    let here = crew.flier.at;
    // The aircraft flies at 3000 feet: within 1000 feet of the second, not of the first.
    crew.flier.world.airspaces = vec![
        area(0.0, 1_900.0, here.moved(300.0, 6.0)),
        area(3_900.0, 9_000.0, here.moved(120.0, 6.0)),
    ];
    crew.unit.state.map.zoom(1);
    crew.pass(0.5);
    let outlines = |crew: &Crew| {
        let ink = Ink::of(crew.frame());
        let closed = ink.lines.into_iter().filter(|line| line.points.len() == 37);
        closed
            .map(|line| (line.colour.a, line.width))
            .collect::<Vec<_>>()
    };
    let sorted = outlines(&crew);
    let faint = sorted.iter().filter(|(alpha, _)| *alpha < 200).count();
    assert_eq!(faint, 1, "{sorted:?}");
    // The one that concerns the aircraft lies over the other.
    assert!(sorted[0].0 < 200 && sorted.last().unwrap().0 == 255);
    set_map(&mut crew, |map| map.airspaces.by_altitude = false);
    crew.pass(0.5);
    assert!(outlines(&crew).iter().all(|(alpha, _)| *alpha == 255));
    set_map(&mut crew, |map| {
        map.airspaces.by_altitude = true;
        map.map_type = MapType::Ifr;
    });
    crew.pass(0.5);
    assert!(outlines(&crew).iter().all(|(alpha, _)| *alpha == 255));
}

#[test]
fn altitude_labels_stand_inside_the_airspace_they_tell_of() {
    let mut crew = Crew::aboard();
    let places = |crew: &Crew| {
        let map = projection(crew);
        let ink = Ink::of(crew.frame());
        let words = ink.words_in(map.rect).filter(|word| word.text == "SFC");
        let places = words.map(|word| {
            let [lat, lon] = map.unproject(word.at);
            LatLon::new(lat, lon)
        });
        places.collect::<Vec<_>>()
    };
    let area = FIELD.moved(275.0, 13.0);
    let labels = places(&crew);
    assert_eq!(labels.len(), 1);
    assert!(labels[0].distance_nm(area) < 2.6);
    set_map(&mut crew, |map| map.airspaces.labels = Shown::Off);
    crew.pass(0.5);
    assert!(places(&crew).is_empty());
}

#[test]
fn relative_motion_points_where_each_aircraft_will_be_seen() {
    let mut crew = Crew::aboard();
    let vectors = |crew: &Crew| {
        let ink = Ink::of(crew.frame());
        // Each dashed vector lies on an unbroken dark line.
        let lines = ink.lines_of(Theme::SHADE).filter(|line| line.width == 4.0);
        let rect = projection(crew).rect;
        let lines = lines.filter(|line| rect.contains(line.points[0]));
        lines.map(|line| line.points.clone()).collect::<Vec<_>>()
    };
    assert!(vectors(&crew).is_empty());
    set_map(&mut crew, |map| map.traffic.relative_vectors = true);
    crew.pass(0.5);
    let map = projection(&crew);
    let own = crew.flier.suite.sensed.gps.unwrap();
    // Half the map spans 15 nautical miles: it looks five minutes ahead.
    let hours = 300.0 / 3_600.0;
    let own_then = own.at.moved(own.track_deg, own.ground_speed_kt * hours);
    let drawn = vectors(&crew);
    assert!(!drawn.is_empty());
    let mut seen = 0;
    for track in &crew.flier.suite.hazards.traffic {
        let other = &track.traffic;
        let start = on_screen(&map, other.at);
        let Some(vector) = drawn.iter().find(|line| apart(line[0], start) < 0.5) else {
            continue;
        };
        seen += 1;
        let then = other
            .at
            .moved(other.track_deg.unwrap(), other.ground_speed_kt * hours);
        let as_seen = own
            .at
            .moved(own_then.course_deg(then), own_then.distance_nm(then));
        let end = on_screen(&map, as_seen);
        assert!(apart(vector[1], end) < 2.0, "{:?} {end:?}", vector[1]);
    }
    assert_eq!(seen, drawn.len());
}
