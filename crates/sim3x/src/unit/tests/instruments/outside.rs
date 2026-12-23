//! The view through the windscreen: ground, airports, towers, traffic and the way ahead.

use sim_glass::{Rect, Rgba8, Theme, pt};

use sim3x_avionics::sensed::{Sensed, Traffic};
use sim3x_avionics::suite::alerts::AlertLevel;
use sim3x_avionics::suite::hazards::HazardKind;

use super::super::album::instruments::{approaching, busy_sky, masts, ridge};
use super::super::painted::{Mark, Shape};
use super::{Crew, faulty, follow_localizer, full, hold_attitude, layout, set_up};

/// The faint colour of the net over the ground.
const NET: Rgba8 = Rgba8::rgba(10, 14, 10, 90);
/// The board of an airport's sign.
const BOARD: Rgba8 = Rgba8::rgb(22, 74, 150);

fn view() -> Rect {
    layout().area
}

/// Quadrilaterals drawn in `colour` in the view: the gates of the way ahead.
fn gates(crew: &Crew, colour: Rgba8) -> Vec<Mark> {
    let mut found = crew.painted_in(view(), colour);
    found.retain(|mark| mark.shape == Shape::Outline && mark.at.len() == 4);
    found
}

#[test]
fn a_net_lies_over_the_ground_with_synthetic_vision() {
    let mut crew = full();
    assert!(crew.painted_in(view(), NET).len() > 10);
    // Its knots stand on whole arc minutes whichever way the aircraft moves.
    set_up(&mut crew, |pfd| pfd.synthetic_vision = false);
    assert!(crew.painted_in(view(), NET).is_empty());
}

#[test]
fn the_sign_of_an_airport_comes_is_named_and_goes() {
    let seen = |nm: f64| {
        let crew = approaching("R09", nm, 0.0, 2_000.0);
        let boards = crew.painted_in(view(), BOARD).len();
        (boards > 0, !crew.words("KTST").is_empty())
    };
    assert_eq!(seen(16.0), (false, false));
    assert_eq!(seen(14.0), (true, false));
    assert_eq!(seen(7.5), (true, true));
    assert_eq!(seen(4.0), (false, false));
}

#[test]
fn the_runway_of_the_approach_stands_in_a_box_and_bears_its_number() {
    let boxes = |crew: &Crew| {
        let marks = crew.painted_in(view(), Theme::WHITE);
        let outlines = marks.iter().filter(|mark| mark.shape == Shape::Outline);
        outlines.filter(|mark| mark.at.len() > 20).count()
    };
    let crew = approaching("R09", 1.5, 0.0, 420.0);
    assert_eq!(boxes(&crew), 2, "its own edge and the box round it");
    assert!(crew.reads("09", Theme::WHITE), "its number");
    let mut crew = approaching("R09", 8.0, 0.0, 2_000.0);
    assert!(crew.words("09").is_empty(), "too far to be read");
    // No approach leads to it.
    crew = full();
    crew.flier.at = sim3x_avionics::demo::FIELD.moved(270.0, 2.0);
    crew.flier.heading_true = 90.0;
    crew.flier.altitude_ft = 700.0;
    crew.pass(0.5);
    assert_eq!(boxes(&crew), 1);
}

#[test]
fn a_runway_far_off_the_heading_is_gray() {
    let mut crew = full();
    let gray = Rgba8::rgb(138, 142, 146);
    crew.flier.at = sim3x_avionics::demo::FIELD.moved(180.0, 3.0);
    crew.flier.heading_true = 0.0;
    crew.flier.altitude_ft = 1_200.0;
    crew.pass(0.5);
    assert_eq!(crew.painted_in(view(), gray).len(), 1);
}

#[test]
fn towers_stand_in_the_view_and_take_the_colour_of_their_alert() {
    let colours = |crew: &Crew| {
        [Theme::WHITE, Theme::YELLOW, Theme::RED].map(|colour| {
            let at = pt(layout().centre.x, layout().centre.y + 20.0);
            crew.painted_in(Rect::centred(at, 60.0, 120.0), colour)
                .iter()
                .any(|mark| mark.shape == Shape::Stroke && mark.at.len() == 2)
        })
    };
    let crew = masts(0.9);
    let alert = crew.flier.suite.hazards.terrain.unwrap();
    assert_eq!(alert.kind, HazardKind::Obstacle);
    let expected = match alert.level {
        AlertLevel::Warning => 2,
        _ => 1,
    };
    assert!(colours(&crew)[expected], "{alert:?}");
    assert!(crew.words("OBSTACLE").len() == 1 && crew.words("TERRAIN").is_empty());
}

#[test]
fn ground_in_conflict_is_shaded_in_the_colour_of_its_alert() {
    let crew = ridge(1_100.0, 90.0);
    let alert = crew.flier.suite.hazards.terrain.unwrap();
    assert_eq!(alert.kind, HazardKind::Terrain);
    let colour = if alert.level == AlertLevel::Warning {
        Theme::RED
    } else {
        Theme::YELLOW
    };
    let shade = Theme::with_alpha(colour, 120);
    assert_eq!(crew.painted_in(view(), shade).len(), 1);
    assert_eq!(crew.words("TERRAIN").len(), 1);
    assert!(full().painted_in(view(), shade).is_empty());
}

#[test]
fn all_traffic_of_known_height_is_in_the_view() {
    let mut crew = faulty(busy_sky);
    let tracks = crew.flier.suite.hazards.traffic.len();
    assert_eq!(tracks, 5);
    // The word of the alert no longer flashes.
    crew.pass(6.0);
    let shown = |crew: &Crew| {
        let of = |colour: Rgba8, wanted: fn(&Mark) -> bool| {
            let marks = crew.painted_in(layout().between_tapes(), colour);
            marks.iter().filter(|mark| wanted(mark)).count()
        };
        let diamond = |mark: &Mark| mark.shape == Shape::Filled && mark.at.len() == 4;
        let alert = |mark: &Mark| matches!(mark.shape, Shape::Disc(_));
        [
            of(Theme::YELLOW, alert),
            of(Theme::WHITE, diamond),
            of(Theme::BLACK, diamond),
        ]
    };
    let with = shown(&crew);
    set_up(&mut crew, |pfd| pfd.traffic = false);
    let without = shown(&crew);
    // A disc, a full diamond and a hollow one: one of unknown height and one within
    // 250 feet are left out.
    let traffic = [0, 1, 2].map(|kind| with[kind] - without[kind]);
    assert_eq!(traffic, [1, 2, 1]);
}

fn behind(sensed: &mut Sensed) {
    let Some(fix) = sensed.gps else { return };
    // A transponder reports pressure altitude.
    let altitude_ft = sensed.air.map(|air| air.pressure_alt_ft + 100.0);
    sensed.traffic = Some(vec![Traffic {
        // Inside the fifth of a nautical mile kept free around a slow aircraft.
        at: fix.at.moved(fix.track_deg - 120.0, 0.15),
        altitude_ft,
        track_deg: Some(fix.track_deg),
        ground_speed_kt: 110.0,
        ..Traffic::default()
    }]);
}

#[test]
fn the_word_of_a_traffic_alert_flashes_for_five_seconds_and_then_stays() {
    let mut crew = full();
    crew.flier.fault = behind;
    let mut seen = [[0, 0], [0, 0]];
    for step in 0..100_usize {
        crew.pass(0.1);
        let shown = crew.words("TRAFFIC").len();
        seen[step / 50][shown] += 1;
    }
    let [first, then] = seen;
    assert!(first[0] > 5 && first[1] > 5, "{seen:?}");
    assert!(then[0] <= 3, "{seen:?}");
    crew.flier.fault = |sensed| sensed.traffic = Some(Vec::new());
    crew.pass(1.0);
    assert!(crew.words("TRAFFIC").is_empty());
}

#[test]
fn an_arrow_points_to_traffic_out_of_the_view() {
    let arrow = |crew: &mut Crew| {
        crew.pass(6.0);
        let word = crew.words("TRAFFIC")[0].middle();
        let plate = Rect::centred(word, 130.0, 18.0);
        let mut marks = crew.painted_in(plate, Theme::BLACK);
        marks.retain(|mark| mark.shape == Shape::Filled && mark.at.len() == 3);
        marks.first().map(|mark| mark.middle().x < word.x)
    };
    assert_eq!(arrow(&mut faulty(behind)), Some(true), "to the left");
    assert_eq!(arrow(&mut faulty(busy_sky)), None, "it is in the view");
}

#[test]
fn gates_are_magenta_white_or_green_after_what_they_belong_to() {
    let mut crew = approaching("R09", 7.2, 0.0, 2_000.0);
    assert!(gates(&crew, Theme::MAGENTA).len() >= 4 - gates(&crew, Theme::WHITE).len());
    assert!(!gates(&crew, Theme::MAGENTA).is_empty());
    crew = approaching("R09", 7.0, 0.0, 2_000.0);
    assert!(
        !gates(&crew, Theme::WHITE).is_empty(),
        "of the leg after this"
    );
    crew = approaching("I09", 9.0, 0.0, 1_900.0);
    follow_localizer(&mut crew);
    assert!(gates(&crew, Theme::GREEN).len() >= 4);
    assert!(gates(&crew, Theme::MAGENTA).is_empty());
}

#[test]
fn the_view_lies_beneath_the_tapes() {
    let crew = approaching("R09", 11.5, 0.45, 2_100.0);
    let painted = crew.painted();
    let last_gate = painted.iter().rposition(|mark| {
        mark.colour == Theme::MAGENTA && mark.shape == Shape::Outline && mark.at.len() == 4
    });
    let tape = painted
        .iter()
        .position(|mark| mark.shape == Shape::Word("TAS".to_owned()));
    assert!(last_gate.unwrap() < tape.unwrap());
}

#[test]
fn a_band_of_the_other_half_stays_in_the_view() {
    let area = view();
    let foot = pt(layout().centre.x + 400.0, area.bottom() - 6.0);
    let head = pt(layout().centre.x + 400.0, area.y + 6.0);
    let last_over = |crew: &Crew, at: sim_glass::Point| {
        let painted = crew.painted();
        let filled = painted.iter().filter(|mark| mark.shape == Shape::Filled);
        let over = filled.filter(|mark| inside(&mark.at, at));
        over.map(|mark| mark.colour).next_back().unwrap()
    };
    let mut crew = full();
    hold_attitude(&mut crew, 0.0, 40.0);
    assert_eq!(last_over(&crew, foot), Theme::GROUND_FAR);
    hold_attitude(&mut crew, 0.0, -40.0);
    assert_eq!(last_over(&crew, head), Theme::SKY_LOW);
}

/// Over drawn terrain, where the lines of the view must lie on the picture.
fn over_terrain(roll: f64, pitch: f64) -> Crew {
    let mut crew = full();
    crew.unit.set_terrain(true);
    hold_attitude(&mut crew, roll, pitch);
    crew
}

/// How often the line of the horizon shows, and a band of the ground or of the sky in its
/// stead. All of them reach across the whole view.
fn horizons(crew: &Crew) -> [usize; 3] {
    let painted = crew.painted();
    let count = |shape: Shape, colour: Rgba8| {
        let same = |mark: &&Mark| mark.shape == shape && mark.colour == colour;
        let across = |mark: &&Mark| {
            let xs = mark.at.iter().map(|at| at.x);
            xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min) > view().w
        };
        painted.iter().filter(same).filter(across).count()
    };
    [
        count(Shape::Stroke, Theme::WHITE),
        count(Shape::Filled, Theme::GROUND_FAR),
        count(Shape::Filled, Theme::SKY_LOW),
    ]
}

#[test]
fn over_drawn_terrain_the_horizon_or_a_band_in_its_stead_always_shows() {
    let missed: Vec<_> = (-100..=100_i32)
        .map(|half| f64::from(half) / 2.0)
        .filter(|pitch| horizons(&over_terrain(0.0, *pitch)).iter().sum::<usize>() != 1)
        .collect();
    assert!(missed.is_empty(), "nose at {missed:?}");
}

/// Whether `at` is inside the polygon `corners`.
fn inside(corners: &[sim_glass::Point], at: sim_glass::Point) -> bool {
    let next = corners.iter().cycle().skip(1);
    let crossed = corners.iter().zip(next).filter(|(a, b)| {
        (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x
    });
    crossed.count() % 2 == 1
}

#[test]
fn a_busy_view_fits_in_its_scene() {
    let mut crew = masts(2.6);
    crew.flier.fault = busy_sky;
    crew.pass(1.0);
    let scenes = crew.frame().sheets.iter().flat_map(|sheet| &sheet.scenes);
    let largest = scenes.map(|slot| slot.scene.len()).max().unwrap();
    assert!(largest < 48 * 1_024, "{largest} of 65536 bytes");
    // Close to the runway its numbers, centreline and box are drawn as well.
    let mut crew = approaching("R09", 1.5, 0.0, 420.0);
    crew.flier.fault = busy_sky;
    crew.pass(1.0);
    for crew in [crew, masts(2.6)] {
        let commands = super::super::painted::most_commands(crew.frame());
        assert!(commands < 3_000, "{commands} of 4096 commands");
    }
}
