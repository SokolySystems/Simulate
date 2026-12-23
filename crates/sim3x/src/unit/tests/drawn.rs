//! What the map draws, against the ground it stands for.

use sim_glass::{MapProjection, Point, Rect, Theme, pt};

use super::album::{set_map, show_page};
use super::crew::Crew;
use super::ink::{Ink, Line};
use crate::unit::act::Page;
use crate::unit::state::RANGES_NM;
use sim3x_avionics::command::Command;
use sim3x_avionics::demo::{FIELD, VARIATION_DEG};
use sim3x_avionics::earth::{FEET_PER_NM, LatLon};
use sim3x_avionics::navdata::{Airspace, AirspaceClass};
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::settings::MapOrientation;

pub(super) fn projection(crew: &Crew) -> MapProjection {
    crew.unit.projection.unwrap()
}

pub(super) fn on_ground(map: &MapProjection, at: Point) -> LatLon {
    let [lat, lon] = map.unproject(at);
    LatLon::new(lat, lon)
}

pub(super) fn on_screen(map: &MapProjection, at: LatLon) -> Point {
    map.project(at.lat_deg, at.lon_deg)
}

/// The corner of the map the scale stands in.
fn scale_corner(map: &MapProjection) -> Rect {
    let rect = map.rect;
    Rect::new(rect.right() - 90.0, rect.bottom() - 30.0, 90.0, 30.0)
}

/// What the scale bar says and what it spans on the ground, nautical miles.
fn scale_of(crew: &Crew) -> [f64; 2] {
    let map = projection(crew);
    let (corner, ink) = (scale_corner(&map), Ink::of(crew.frame()));
    let words: Vec<&str> = ink
        .words_in(corner)
        .map(|word| word.text.as_str())
        .collect();
    let number: f64 = words.iter().find_map(|word| word.parse().ok()).unwrap();
    let says = if words.contains(&"FT") {
        number / FEET_PER_NM
    } else {
        assert!(words.contains(&"NM"), "{words:?}");
        number
    };
    let bar =
        |line: &&Line| line.points.len() == 4 && line.points.iter().all(|p| corner.contains(*p));
    let bar = ink.lines.iter().find(bar).unwrap();
    let ends = [bar.points[0], bar.points[3]];
    let spans = f64::from(ends[1].x - ends[0].x) * map.metres_per_pixel() / 1_852.0;
    if says <= 12.0 {
        // The scale of a wider map differs between its corner and its middle.
        let [a, b] = ends.map(|at| on_ground(&map, at));
        assert!((a.distance_nm(b) / spans - 1.0).abs() < 0.02, "{says}");
    }
    [says, spans]
}

#[test]
fn the_scale_bar_is_as_long_as_it_says_at_every_range_and_on_every_map() {
    let mut crew = Crew::aboard();
    let pages = [
        Page::Map,
        Page::Charts,
        Page::Waypoint,
        Page::Plan,
        Page::Weather,
        Page::Terrain,
    ];
    for page in pages {
        show_page(&mut crew, page);
        for (index, range) in RANGES_NM.into_iter().enumerate() {
            crew.unit.state.map.range = index;
            crew.look();
            let [says, spans] = scale_of(&crew);
            assert!(
                (spans / says - 1.0).abs() < 0.01,
                "{page:?}: {says} {spans}"
            );
            assert!(
                (says / range - 1.0).abs() < 0.01,
                "{page:?}: {says} {range}"
            );
        }
    }
}

#[test]
fn a_course_held_up_runs_straight_up_the_map() {
    let mut crew = Crew::aboard();
    let leg = |crew: &Crew| {
        let map = projection(crew);
        let leg = crew.flier.suite.fms.leg.clone().unwrap();
        let fix = crew.flier.suite.sensed.gps.unwrap();
        // The course where the aircraft is: a great circle turns along the way.
        let along = fix
            .at
            .moved(crew.flier.suite.fms.guidance.unwrap().course_deg, 1.0);
        assert!(leg.from.distance_nm(leg.to.point.at) > 1.0);
        [fix.at, along].map(|at| on_screen(&map, at))
    };
    set_map(&mut crew, |map| map.orientation = MapOrientation::CourseUp);
    crew.pass(0.5);
    let [here, ahead] = leg(&crew);
    assert!((ahead.x - here.x).abs() < 0.5 && ahead.y < here.y - 5.0);
}

#[test]
fn a_held_course_is_drawn_through_its_waypoint_and_the_leg_is_not() {
    let mut crew = Crew::aboard();
    let held = 140.0;
    crew.flier.send(Command::Plan(PlanCommand::Obs(Some(held))));
    crew.pass(0.5);
    let map = projection(&crew);
    let at = crew.flier.suite.fms.leg.clone().unwrap().to.point.at;
    let ink = Ink::of(crew.frame());
    let map_line = |line: &&Line| line.width == 4.0;
    let lines: Vec<&Line> = ink.lines_of(Theme::MAGENTA).filter(map_line).collect();
    assert_eq!(lines.len(), 1);
    let [a, b] = [lines[0].points[0], lines[0].points[1]].map(|p| on_ground(&map, p));
    let true_course = held + VARIATION_DEG;
    // A great circle turns along the way, so its course is told at the waypoint.
    let off = (at.course_deg(b) - true_course).abs();
    assert!(off < 0.1, "{} for {true_course}", at.course_deg(b));
    let to = a.distance_nm(at) + at.distance_nm(b) - a.distance_nm(b);
    assert!(to < 0.05, "{to} beside the waypoint");
}

#[test]
fn vectors_to_final_draw_one_line_along_the_final_course() {
    let mut crew = Crew::aboard();
    crew.flier.send(Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: "R09".to_owned(),
        transition: None,
        activate: false,
    }));
    crew.flier.send(Command::Plan(PlanCommand::VectorsToFinal));
    crew.pass(0.5);
    let map = projection(&crew);
    let ink = Ink::of(crew.frame());
    let on_map = |line: &&Line| line.points.iter().any(|p| map.rect.contains(*p));
    let lines: Vec<&Line> = ink.lines_of(Theme::MAGENTA).filter(on_map).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let far = on_ground(&map, lines[0].points[0]);
    // The final course of the demonstration's runway is due east through the field.
    assert!(far.about(FIELD, 270.0).across_nm.abs() < 0.2);
}

fn with_airspace(class: AirspaceClass, outline: Vec<LatLon>) -> (Crew, MapProjection, Ink) {
    let mut crew = Crew::aboard();
    crew.flier.world.airspaces = vec![Airspace {
        name: "TEST".to_owned(),
        class,
        floor_ft: 0.0,
        ceiling_ft: 3_000.0,
        agency: None,
        outline,
    }];
    crew.unit.state.map.zoom(1);
    crew.pass(0.5);
    let (map, ink) = (projection(&crew), Ink::of(crew.frame()));
    (crew, map, ink)
}

/// A circle of `sides` round where the aircraft starts.
fn circle(nm: f64, sides: u16) -> Vec<LatLon> {
    let centre = Crew::aboard().flier.at;
    let turned = |side: u16| 360.0 * f64::from(side) / f64::from(sides);
    (0..sides)
        .map(|side| centre.moved(turned(side), nm))
        .collect()
}

/// The lines of the thinner, lighter colour an airspace is drawn in.
fn light(ink: &Ink, blue: u8) -> Vec<&Line> {
    let lines = ink.lines.iter();
    lines
        .filter(|line| line.colour.b == blue && line.width < 4.5)
        .collect()
}

/// The share of the chain of lines `along` that the ink of `lines` covers.
fn covered(along: &Line, lines: &[&Line]) -> f32 {
    let sides = along.points.iter().zip(along.points.iter().skip(1));
    let places: Vec<Point> = sides
        .flat_map(|(a, b)| {
            let count = ((a.x - b.x).hypot(a.y - b.y) * 4.0).ceil() as u16;
            (0..count).map(move |step| {
                let share = f32::from(step) / f32::from(count);
                pt(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
            })
        })
        .collect();
    let inked = |at: &&Point| lines.iter().any(|line| off(line, **at) <= line.width / 2.0);
    places.iter().filter(inked).count() as f32 / places.len() as f32
}

/// Distance from `at` to the nearest side of `line`.
fn off(line: &Line, at: Point) -> f32 {
    let sides = line.points.iter().zip(line.points.iter().skip(1));
    sides
        .map(|(a, b)| {
            let [x, y] = [b.x - a.x, b.y - a.y];
            let along = ((at.x - a.x) * x + (at.y - a.y) * y) / (x * x + y * y);
            let share = along.clamp(0.0, 1.0);
            (a.x + x * share - at.x).hypot(a.y + y * share - at.y)
        })
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn class_d_is_dashed_however_many_sides_its_outline_has() {
    for sides in [6, 30, 180] {
        let (_, _, ink) = with_airspace(AirspaceClass::D, circle(5.0, sides));
        let around = ink
            .lines
            .iter()
            .find(|line| line.points.len() > 6 && line.points.first() == line.points.last());
        let share = covered(around.unwrap(), &light(&ink, 236));
        assert!(
            (0.65..0.85).contains(&share),
            "{sides} sides: {share} drawn"
        );
    }
}

#[test]
fn restricted_and_military_areas_have_teeth_on_their_inner_side() {
    let classes = [
        (AirspaceClass::Restricted, 204),
        (AirspaceClass::Prohibited, 204),
        (AirspaceClass::Warning, 204),
        (AirspaceClass::Military, 196),
    ];
    let mut backward = circle(5.0, 24);
    backward.reverse();
    for (class, blue) in classes {
        for outline in [circle(5.0, 24), backward.clone()] {
            let (crew, map, ink) = with_airspace(class, outline);
            let middle = on_screen(&map, Crew::aboard().flier.at);
            let edge = on_screen(&map, Crew::aboard().flier.at.moved(90.0, 5.0));
            let radius = (edge.x - middle.x).hypot(edge.y - middle.y);
            let points = light(&ink, blue).into_iter().flat_map(|line| &line.points);
            let off = |p: &Point| (p.x - middle.x).hypot(p.y - middle.y) - radius;
            let (mut inside, mut outside) = (0, 0);
            for point in points {
                inside += u32::from(off(point) < -4.0);
                outside += u32::from(off(point) > 1.0);
            }
            assert!(inside > 60 && outside == 0, "{class:?}: {inside} {outside}");
            drop(crew);
        }
    }
}

#[test]
fn a_sky_full_of_toothed_airspace_is_drawn_whole() {
    let mut crew = Crew::aboard();
    let area = |index: u16| Airspace {
        name: format!("R-{index}"),
        class: AirspaceClass::Restricted,
        floor_ft: 0.0,
        ceiling_ft: 18_000.0,
        agency: None,
        outline: circle(2.0 + f64::from(index) * 0.2, 90),
    };
    crew.flier.world.airspaces = (0..80).map(area).collect();
    // A scene that holds too much is refused, and the frame with it.
    for range in 8..15 {
        crew.unit.state.map.range = range;
        crew.pass(0.5);
    }
}
