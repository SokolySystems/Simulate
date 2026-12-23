//! The pointer on the map, what it finds, and distances measured with it.

use sim_glass::{Point, Rect, Rgba8, Theme, pt};

use super::super::album::set_map;
use super::super::crew::Crew;
use super::super::drawn::{on_screen, projection};
use super::super::ink::Ink;
use crate::unit::Key;
use crate::unit::act::{Act, MapAct, Page, PointFor, Popup, Told};
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::settings::{Airways, MapType};

fn look_near(crew: &mut Crew, at: LatLon) {
    crew.unit.state.map.act(MapAct::Go(at));
    crew.unit.state.map.cursor = None;
    crew.pass(0.5);
}

/// Touches the place `at` of the map.
fn touch(crew: &mut Crew, at: LatLon) {
    crew.finger(&[on_screen(&projection(crew), at)]);
}

/// The strip along the foot of the map.
fn strip(crew: &Crew) -> Rect {
    let rect = projection(crew).rect;
    Rect::new(rect.x, rect.bottom() - 62.0, rect.w, 62.0)
}

/// The kind and the name on the strip's button.
fn feature(crew: &Crew) -> [String; 2] {
    let strip = strip(crew);
    let ink = Ink::of(crew.frame());
    let left = Rect::new(strip.x, strip.y, strip.w / 2.0, strip.h);
    let words: Vec<&str> = ink.words_in(left).map(|word| word.text.as_str()).collect();
    // The names of the map lie beneath the strip.
    let [.., kind, name] = words.as_slice() else {
        panic!("{words:?}");
    };
    [(*kind).to_owned(), (*name).to_owned()]
}

/// The window the strip's button opens.
fn more(crew: &mut Crew) -> Told {
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Feature(_))));
    match crew.top() {
        Some(Popup::Feature(told)) => told.as_ref().clone(),
        other => panic!("{other:?}"),
    }
}

fn fact(told: &Told, name: &str) -> String {
    let fact = told.facts.iter().find(|(fact, _)| *fact == name);
    fact.unwrap().1.clone()
}

#[test]
fn a_symbol_is_called_what_it_is_and_its_box_says_more() {
    let mut crew = Crew::aboard();
    let cases = [
        ("KTST", ["Airport", "KTST"], "50FT MSL"),
        ("TSV", ["VOR", "TSV"], "TSV POINT"),
        ("ESTER", ["Intersection", "ESTER"], "ESTER"),
    ];
    look_near(&mut crew, FIELD);
    for (ident, expected, says) in cases {
        let point = crew.flier.world.named(ident, FIELD).remove(0);
        touch(&mut crew, point.at);
        assert_eq!(feature(&crew), expected);
        let map = projection(&crew);
        let at = on_screen(&map, point.at);
        let near = Rect::centred(at, 200.0, 180.0);
        assert!(Ink::of(crew.frame()).says(near, says), "{ident}: {says}");
    }
}

#[test]
fn the_arrows_turn_through_what_lies_there_both_ways() {
    let mut crew = Crew::aboard();
    // Inside the restricted area, on the heliport.
    let heliport = FIELD.moved(265.0, 13.0);
    look_near(&mut crew, heliport);
    touch(&mut crew, heliport);
    let turn = |crew: &mut Crew, by: i32| {
        crew.tap(&Act::Map(MapAct::TurnFeature(by)));
        feature(crew)
    };
    let first = feature(&crew);
    let second = turn(&mut crew, 1);
    assert_ne!(first, second);
    assert_eq!(turn(&mut crew, -1), first);
    let last = turn(&mut crew, -1);
    assert_ne!(last, first);
    assert_eq!(turn(&mut crew, 1), first);
    let mut all = vec![first.clone()];
    loop {
        let next = turn(&mut crew, 1);
        if next == first {
            break;
        }
        all.push(next);
    }
    assert_eq!(all.last(), Some(&last));
    assert!(
        all.contains(&["Airspace".to_owned(), "R-9901".to_owned()]),
        "{all:?}"
    );
    // With one thing there the arrows are there but do nothing.
    let lone = crew.flier.world.named("GAMMA", FIELD).remove(0).at;
    look_near(&mut crew, lone);
    touch(&mut crew, lone);
    assert_eq!(feature(&crew), ["Intersection", "GAMMA"]);
    assert!(!crew.offers(|act| matches!(act, Act::Map(MapAct::TurnFeature(_)))));
}

#[test]
fn the_strip_tells_bearing_distance_and_time_from_the_aircraft() {
    let mut crew = Crew::aboard();
    look_near(&mut crew, FIELD);
    touch(&mut crew, FIELD);
    let fix = crew.flier.suite.sensed.gps.unwrap();
    let ink = Ink::of(crew.frame());
    let words: Vec<&str> = ink
        .words_in(strip(&crew))
        .map(|word| word.text.as_str())
        .collect();
    let bearing = fix.at.course_deg(FIELD) - crew.flier.suite.flight.variation_deg;
    assert!(
        words.contains(&format!("{bearing:03.0}").as_str()),
        "{words:?}"
    );
    assert!(words.contains(&"°M"), "{words:?}");
    let seconds = fix.at.distance_nm(FIELD) / fix.ground_speed_kt * 3_600.0;
    let time = words.iter().find(|word| word.matches(':').count() == 2);
    let told: Vec<f64> = time
        .unwrap()
        .split(':')
        .map(|n| n.parse().unwrap())
        .collect();
    let told = told[0] * 3_600.0 + told[1] * 60.0 + told[2];
    assert!((told - seconds).abs() <= 1.5, "{told} {seconds}");
}

#[test]
fn an_airway_is_a_feature_with_a_page_that_leads_to_its_ends() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| map.navaids.airways = Airways::Both);
    let named = |crew: &Crew, ident: &str| crew.flier.world.named(ident, FIELD).remove(0);
    let middle = |crew: &Crew, [from, to]: [&str; 2]| {
        let [from, to] = [named(crew, from).at, named(crew, to).at];
        from.moved(from.course_deg(to), from.distance_nm(to) * 0.4)
    };
    let cases = [
        (["TSV", "GAMMA"], "Low Altitude Airway", "V12", "2000FT"),
        (["TSV", "COL"], "High Altitude Airway", "J80", "18000FT"),
        // The database has no altitude for this leg.
        (["BRAVO", "TSV"], "Low Altitude Airway", "V1", "_____FT"),
    ];
    for (ends, kind, route, minimum) in cases {
        let at = middle(&crew, ends);
        look_near(&mut crew, at);
        touch(&mut crew, at);
        let mut turns = 0;
        while feature(&crew) != ["Airway", route] {
            assert!(turns < 9, "no {route} at {at:?}");
            turns += 1;
            crew.tap(&Act::Map(MapAct::TurnFeature(1)));
        }
        let told = more(&mut crew);
        assert_eq!((told.kind, told.name.as_str()), (kind, route));
        assert_eq!(fact(&told, "MEA"), minimum);
        let nm: f64 = fact(&told, "Distance")
            .trim_end_matches("NM")
            .parse()
            .unwrap();
        let [from, to] = ends.map(|ident| named(&crew, ident));
        assert!((nm - from.at.distance_nm(to.at)).abs() < 0.06, "{nm}");
        crew.tap_on(|act| match act {
            Act::All(acts) => acts.contains(&Act::Take(PointFor::Look, Box::new(to.clone()))),
            _ => false,
        });
        assert_eq!(crew.unit.state.page, Page::Waypoint);
        assert_eq!(crew.unit.state.looked_up, Some(to));
        crew.unit.state.show(Page::Map);
    }
}

#[test]
fn airspace_traffic_and_obstacles_open_what_is_known_of_them() {
    let mut crew = Crew::aboard();
    let area = FIELD.moved(275.0, 13.0);
    look_near(&mut crew, area);
    touch(&mut crew, area);
    assert_eq!(feature(&crew), ["Airspace", "R-9901"]);
    let told = more(&mut crew);
    assert_eq!(fact(&told, "Class"), "Restricted");
    assert_eq!(fact(&told, "Ceiling"), "18000FT MSL");
    assert_eq!(fact(&told, "Floor"), "SFC");
    crew.key(Key::Back);

    let other = crew.flier.suite.hazards.traffic[0].traffic.clone();
    look_near(&mut crew, other.at);
    let other = crew.flier.suite.hazards.traffic[0].traffic.clone();
    touch(&mut crew, other.at);
    assert_eq!(feature(&crew)[0], "Traffic");
    let told = more(&mut crew);
    assert_eq!(told.name, other.ident);
    assert!(fact(&told, "Ground Speed").ends_with("KT"));
    crew.key(Key::Back);

    let obstacle = crew.flier.world.obstacles[0];
    crew.unit.state.map.zoom(4);
    look_near(&mut crew, obstacle.at);
    touch(&mut crew, obstacle.at);
    assert_eq!(feature(&crew)[0], "Obstacle");
    let height = fact(&more(&mut crew), "Height");
    assert_eq!(height, format!("{:.0}FT AGL", obstacle.height_ft));
}

/// The dots of `colour` between the two points of a measured distance.
fn dotted(crew: &Crew, [from, to]: [Point; 2], colour: Rgba8) -> usize {
    let ink = Ink::of(crew.frame());
    let length = (to.x - from.x).hypot(to.y - from.y);
    let off = |at: &Point| {
        let across = (at.x - from.x) * (to.y - from.y) - (at.y - from.y) * (to.x - from.x);
        across.abs() / length
    };
    let dots = ink.lines_of(colour);
    let dots = dots.filter(|line| line.width < 3.0 && line.points.iter().all(|p| off(p) < 0.5));
    dots.count()
}

#[test]
fn a_distance_is_measured_from_the_place_that_is_set() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.tap_on(|act| match act {
        Act::All(acts) => acts.contains(&Act::Map(MapAct::Measure)),
        _ => false,
    });
    // The pointer stands on the aircraft, so the first distance is from there to there.
    let here = crew.flier.suite.sensed.gps.unwrap().at;
    let reference = |act: &Act| matches!(act, Act::Map(MapAct::Reference(_)));
    let at = |act: &Act| match act {
        Act::Map(MapAct::Reference(at)) => Some(*at),
        _ => None,
    };
    let offered = crew.unit.hits.iter().find_map(|hit| at(&hit.action));
    assert!(offered.unwrap().distance_nm(here) < 1.5);
    let [from, to] = [pt(900.0, 250.0), pt(1_100.0, 500.0)];
    crew.finger(&[from]);
    crew.tap_on(reference);
    crew.finger(&[to]);
    let look = &crew.unit.state.map;
    let measured = [look.measured_from.unwrap(), look.cursor.unwrap()];
    let map = projection(&crew);
    let ends = measured.map(|at| on_screen(&map, at));
    assert!((ends[0].x - from.x).hypot(ends[0].y - from.y) < 21.0);
    let dots = dotted(&crew, ends, Theme::WHITE);
    assert!(dots > 20, "{dots}");
    // On white ground the dots are black.
    set_map(&mut crew, |map| map.map_type = MapType::Ifr);
    crew.look();
    assert_eq!(dotted(&crew, ends, Theme::BLACK), dots);
    assert_eq!(dotted(&crew, ends, Theme::WHITE), 0);
    set_map(&mut crew, |map| map.map_type = MapType::Vfr);
    crew.look();
    let nm = measured[0].distance_nm(measured[1]);
    let ink = Ink::of(crew.frame());
    let told: Vec<f64> = ink
        .words_in(strip(&crew))
        .filter_map(|word| word.text.parse().ok())
        .collect();
    assert!(told.iter().any(|n| (n - nm).abs() < 0.06), "{nm}: {told:?}");
    // Back leaves measuring and follows the aircraft again.
    crew.key(Key::Back);
    let look = &crew.unit.state.map;
    assert!(!look.points() && look.measured_from.is_none());
    assert!(!crew.offers(reference));
}
