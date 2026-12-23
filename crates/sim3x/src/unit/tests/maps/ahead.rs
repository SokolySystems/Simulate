//! The lines that show on the map what the synthetic view shows of the ground.

use sim_glass::{MapContent, MapProjection};

use super::super::album::set_map;
use super::super::crew::Crew;
use super::super::drawn::{on_screen, projection};
use super::super::ink::Ink;
use super::setting_up::turn_to;
use crate::unit::Key;
use crate::unit::act::Act;
use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::demo::VARIATION_DEG;
use sim3x_avionics::earth::wrap_180;
use sim3x_avionics::suite::settings::MapOrientation;

/// The place of the tab with the switch.
const MISC: usize = 8;

/// The true directions the thin white dashes from the aircraft run in, from left to right.
fn drawn(crew: &Crew, map: &MapProjection) -> Vec<f64> {
    let from = on_screen(map, crew.flier.suite.sensed.gps.unwrap().at);
    let ink = Ink::of(crew.frame());
    let mut found: Vec<f64> = Vec::new();
    for line in ink.lines.iter().filter(|line| line.width == 1.8) {
        let [a, b] = [line.points[0], line.points[1]];
        // The first dash of each line starts at the aircraft.
        if (a.x - from.x).hypot(a.y - from.y) < 1.0 {
            let on_screen = f64::from((b.x - a.x).atan2(a.y - b.y)).to_degrees();
            found.push(on_screen + map.up_true_deg);
        }
    }
    found.sort_by(f64::total_cmp);
    found
}

/// Turns the lines on or off as a crew does.
fn switch(crew: &mut Crew) {
    turn_to(crew, MISC);
    let mut setup = crew.flier.suite.settings.map;
    setup.field_of_view = !setup.field_of_view;
    crew.tap(&Act::Send(Command::Set(Setting::Map(setup))));
    crew.key(Key::Back);
    crew.pass(0.5);
}

/// How far to each side of the nose the view the host is asked for reaches.
fn asked(crew: &Crew) -> [f64; 2] {
    let maps = crew.frame().sheets.iter().flat_map(|sheet| &sheet.maps);
    let mut views = maps.filter_map(|map| match &map.content {
        MapContent::Conformal(view) => Some((map.rect, *view)),
        _ => None,
    });
    let (rect, view) = views.next().unwrap();
    let focal = view.pixels_per_degree * 180.0 / std::f64::consts::PI;
    let left = view.boresight[0];
    let right = f64::from(rect.w) - left;
    [
        -(left / focal).atan().to_degrees(),
        (right / focal).atan().to_degrees(),
    ]
}

#[test]
fn dashed_lines_show_the_sides_of_the_synthetic_view_if_the_crew_wants_them() {
    let mut crew = Crew::aboard();
    crew.unit.set_terrain(true);
    for orientation in [MapOrientation::NorthUp, MapOrientation::TrackUp] {
        set_map(&mut crew, |map| map.orientation = orientation);
        crew.pass(0.5);
        assert!(drawn(&crew, &projection(&crew)).is_empty());
        switch(&mut crew);
        let lines = drawn(&crew, &projection(&crew));
        let [left, right] = asked(&crew);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let attitude = crew.flier.suite.sensed.attitude.unwrap();
        let nose = attitude.heading_deg.unwrap() + VARIATION_DEG;
        let lines: Vec<f64> = lines.iter().map(|deg| wrap_180(deg - nose)).collect();
        assert!((lines[0] - left).abs() < 0.2, "{lines:?} {left}");
        assert!((lines[1] - right).abs() < 0.2, "{lines:?} {right}");
        switch(&mut crew);
    }
}

#[test]
fn there_are_no_such_lines_without_a_synthetic_view() {
    let mut crew = Crew::aboard();
    set_map(&mut crew, |map| map.field_of_view = true);
    crew.pass(0.5);
    assert_eq!(drawn(&crew, &projection(&crew)).len(), 2);
    crew.flier.suite.settings.pfd.synthetic_vision = false;
    crew.pass(0.5);
    assert!(drawn(&crew, &projection(&crew)).is_empty());
    crew.flier.suite.settings.pfd.synthetic_vision = true;
    crew.flier.fault = |sensed| {
        if let Some(attitude) = &mut sensed.attitude {
            attitude.heading_deg = None;
        }
    };
    crew.pass(0.5);
    assert!(drawn(&crew, &projection(&crew)).is_empty());
}
