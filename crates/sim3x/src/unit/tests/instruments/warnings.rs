//! What has failed or is not ready, and what the pilot is warned of.

use sim_glass::{Rect, Theme, pt};

use sim3x_avionics::Command;
use sim3x_avionics::command::NavCommand;
use sim3x_avionics::navdata::EmptyNavDb;
use sim3x_avionics::sensed::{Sensed, Standby};
use sim3x_avionics::suite::afcs::{AfcsKey, SpeedLimit};
use sim3x_avionics::suite::nav::BearingSource;

use super::super::album::instruments::{much_fails, ridge};
use super::super::painted::{Shape, marks};
use super::{Crew, card, faulty, full, hold_attitude, layout};
use crate::unit::act::{Act, Entry, Popup};

/// Lines of the pitch scale: they are as wide as those of nothing else there.
fn pitch_scale(crew: &Crew) -> usize {
    crew.words("5").len() + crew.words("10").len()
}

#[test]
fn a_reference_that_finds_its_level_says_how_far_it_is() {
    let mut crew = faulty(|sensed| {
        sensed.on_ground = true;
        (sensed.attitude, sensed.aligning) = (None, Some(0.25));
    });
    assert!(crew.reads("AHRS ALIGN", Theme::YELLOW));
    assert!(crew.words("KEEP WINGS LEVEL").is_empty() && crew.words("ATTITUDE FAIL").is_empty());
    assert_eq!(pitch_scale(&crew), 0);
    let bar = |crew: &Crew, word: &str| {
        let word = crew.words(word)[0].middle();
        let at = Rect::centred(pt(word.x, word.y + 23.0), 180.0, 18.0);
        let dim = Theme::mix(Theme::YELLOW, Theme::BLACK, 0.55);
        let done = crew.painted_in(at, dim);
        let edges = done[0].at.iter().map(|at| at.x);
        edges.clone().fold(0.0, f32::max) - edges.fold(f32::MAX, f32::min)
    };
    let quarter = bar(&crew, "AHRS ALIGN");
    crew.flier.fault = |sensed| (sensed.attitude, sensed.aligning) = (None, Some(0.75));
    crew.pass(0.5);
    // In flight without an attitude the words are others.
    assert!((bar(&crew, "ALIGNING") / quarter - 3.0).abs() < 0.05);
    assert!(crew.reads("ALIGNING", Theme::YELLOW) && crew.reads("KEEP WINGS LEVEL", Theme::YELLOW));
    // One that aligns again gives an attitude meanwhile, and it is shown.
    crew.flier.fault = |sensed| sensed.aligning = Some(0.5);
    crew.pass(0.5);
    assert!(crew.reads("AHRS ALIGN", Theme::YELLOW) && pitch_scale(&crew) > 0);
    assert!(crew.words("KEEP WINGS LEVEL").is_empty() && crew.words("ALIGNING").is_empty());
}

#[test]
fn a_lost_attitude_leaves_no_marks_of_bank() {
    let crew = faulty(|sensed| sensed.attitude = None);
    assert!(crew.reads("ATTITUDE FAIL", Theme::YELLOW));
    let above = Rect::centred(layout().centre, 300.0, 300.0);
    assert!(crew.painted_in(above, Theme::GREEN).is_empty());
    assert_eq!(pitch_scale(&crew), 0);
}

#[test]
fn what_has_no_data_is_crossed_with_its_name() {
    let crossed = |crew: &Crew, name: &str| {
        crew.words(name).iter().any(|word| {
            let near = Rect::centred(word.middle(), 100.0, 31.0);
            let arms = crew.painted_in(near, Theme::RED);
            let arms = arms.iter().filter(|mark| mark.shape == Shape::Stroke);
            word.colour == Theme::YELLOW && arms.count() == 2
        })
    };
    let vertical = |crew: &Crew| {
        let scale = layout().vertical;
        let marks = crew.painted_in(scale, Theme::RED);
        marks.iter().filter(|m| m.shape == Shape::Stroke).count()
    };
    let crew = full();
    assert!(!crossed(&crew, "TAS") && !crossed(&crew, "GS") && !crossed(&crew, "OAT"));
    assert_eq!(vertical(&crew), 0);
    let crew = faulty(|sensed| sensed.air = None);
    assert!(crossed(&crew, "TAS") && crossed(&crew, "OAT") && !crossed(&crew, "GS"));
    assert_eq!(vertical(&crew), 2);
    let mut crew = full();
    crew.flier.gps = false;
    crew.pass(3.0);
    assert!(crossed(&crew, "GS") && !crossed(&crew, "TAS"));
}

#[test]
fn more_alerts_than_lines_have_a_sign_in_place_of_the_last() {
    let sign = |crew: &Crew| {
        let compass = layout().compass;
        let last = pt(compass.x + 210.0, compass.y + 50.0);
        let marks = crew.painted_in(Rect::centred(last, 60.0, 40.0), Theme::WHITE);
        let mut arrows = marks.iter().filter(|mark| mark.shape == Shape::Filled);
        arrows.any(|mark| mark.at.len() == 3)
    };
    let crew = faulty(much_fails);
    let alerts = &crew.flier.suite.alerts.crew;
    assert!(alerts.len() > 7);
    let shown = alerts.iter().filter(|a| !crew.words(&a.text).is_empty());
    assert_eq!(shown.count(), 6);
    assert!(sign(&crew));
    assert!(!sign(&faulty(|sensed| sensed.air = None)));
}

fn contradicted(sensed: &mut Sensed) {
    let mut other = sensed.attitude;
    if let Some(other) = &mut other {
        other.pitch_deg += 9.0;
        other.heading_deg = None;
    }
    sensed.standby = Some(Standby {
        air: None,
        attitude: other,
    });
}

#[test]
fn a_standby_that_contradicts_or_is_silent_is_told_apart() {
    let crew = faulty(contradicted);
    let corner = layout().area;
    let corner = Rect::new(
        corner.right() - 130.0,
        corner.bottom() - 140.0,
        130.0,
        140.0,
    );
    let word = crew.words("ATT MISCOMP")[0].clone();
    assert!(word.colour == Theme::YELLOW && corner.contains(word.at[0]));
    for name in ["HDG NO COMP", "IAS NO COMP", "ALT NO COMP"] {
        assert!(crew.reads(name, Theme::WHITE), "{name}");
    }
    assert!(full().words("ATT MISCOMP").is_empty());
}

#[test]
fn an_unusual_attitude_leaves_out_what_matters_less() {
    let mut crew = full();
    let other = |crew: &Crew| {
        let least = ["BARO MIN", "NRST"].map(|word| crew.words(word).len());
        least.into_iter().sum::<usize>()
    };
    let bearing = NavCommand::Bearing(0, BearingSource::NearestAirport);
    crew.flier.send(Command::Nav(bearing));
    crew.pass(0.2);
    assert_eq!(other(&crew), 2);
    for [roll, pitch] in [[66.0, 0.0], [-66.0, 0.0], [0.0, 31.0], [0.0, -21.0]] {
        hold_attitude(&mut crew, roll, pitch);
        assert_eq!(other(&crew), 0, "{roll} {pitch}");
        assert!(crew.words("TAS").len() == 1);
        assert!(crew.offers(|act| *act == Act::Enter(Entry::Heading)));
    }
    for [roll, pitch] in [[64.0, 0.0], [0.0, 29.0], [0.0, -19.0]] {
        hold_attitude(&mut crew, roll, pitch);
        assert_eq!(other(&crew), 2, "{roll} {pitch}");
    }
}

#[test]
fn red_chevrons_begin_at_fifty_up_and_thirty_down() {
    let mut crew = full();
    let round = Rect::centred(layout().centre, 150.0, 150.0);
    let mut chevrons = |pitch: f64| {
        hold_attitude(&mut crew, 0.0, pitch);
        let marks = crew.painted_in(round, Theme::RED);
        // Each has two legs. Where they lie tells which way they point.
        let lowest = marks.iter().flat_map(|mark| &mark.at).map(|at| at.y);
        (
            marks.len() / 2,
            lowest.fold(0.0, f32::max) - layout().centre.y,
        )
    };
    assert_eq!(chevrons(40.0).0, 0);
    assert_eq!(chevrons(-22.0).0, 0);
    let (count, tip) = chevrons(50.0);
    assert!(count >= 1 && tip.abs() < 3.0, "its tip is at fifty: {tip}");
    assert!(chevrons(-31.0).0 >= 1);
}

#[test]
fn the_angle_of_attack_shows_in_steps_up_to_the_stall() {
    let shown = |fault: fn(&mut Sensed)| {
        let crew = faulty(fault);
        let at = pt(layout().centre.x - 81.0, layout().centre.y - 25.0);
        let gauge = Rect::centred(at, 38.0, 97.0);
        [Theme::GREEN, Theme::YELLOW, Theme::RED]
            .map(|colour| !crew.painted_in(gauge, colour).is_empty())
    };
    let low = shown(|sensed| set_incidence(sensed, Some(0.3)));
    assert_eq!(low, [false; 3]);
    let approach = shown(|sensed| set_incidence(sensed, Some(0.55)));
    assert_eq!(approach, [true, false, false]);
    let caution = shown(|sensed| set_incidence(sensed, Some(0.75)));
    assert_eq!(caution, [true, true, false]);
    assert_eq!(shown(|sensed| set_incidence(sensed, Some(0.95))), [true; 3]);
    let absent = shown(|sensed| set_incidence(sensed, None));
    assert_eq!(absent, [false; 3], "an aircraft without the probe");
}

fn set_incidence(sensed: &mut Sensed, aoa: Option<f64>) {
    if let Some(air) = &mut sensed.air {
        air.aoa = aoa;
    }
}

#[test]
fn the_timer_opens_from_the_status_bar() {
    let mut crew = full();
    let at = crew.words("TMR ")[0].middle();
    crew.finger(&[pt(at.x + 6.0, at.y)]);
    assert_eq!(crew.top(), Some(&Popup::Timer));
    assert!(!crew.offers(|act| *act == Act::Continue));
    assert!(crew.painted_in(card(), Theme::MAGENTA).len() > 1);
}

#[test]
fn trim_is_asked_for_below_the_symbol_with_an_arrow_at_each_side() {
    let mut crew = full();
    crew.flier.send(Command::Afcs(AfcsKey::Autopilot));
    let mut asked = |effort: f64, word: &str| {
        crew.flier.servos.pitch_effort = effort;
        crew.pass(0.3);
        let word = crew.words(word)[0].clone();
        let at = word.middle();
        assert!(word.colour == Theme::BLACK && at.y > layout().centre.y + 30.0);
        let plate = Rect::centred(at, 140.0, 20.0);
        assert!(!crew.painted_in(plate, Theme::YELLOW).is_empty());
        let mut heads = crew.painted_in(plate, Theme::BLACK);
        heads.retain(|mark| mark.shape == Shape::Filled && mark.at.len() == 3);
        // The tip is the corner that stands alone, over or under the other two.
        let up = heads.iter().filter(|m| m.at[0].y < m.at[1].y);
        (heads.len(), up.count())
    };
    assert_eq!(asked(0.9, "TRIM UP"), (2, 2));
    assert_eq!(asked(-0.9, "TRIM DOWN"), (2, 0));
}

#[test]
fn a_failed_pitch_trim_is_told_whatever_the_autopilot_does() {
    let mut crew = full();
    assert!(crew.words("PTRIM").is_empty());
    let plate = |crew: &Crew| {
        let word = crew.words("PTRIM")[0].clone();
        let at = Rect::centred(word.middle(), 66.0, 18.0);
        assert!(word.colour == Theme::WHITE && word.middle().y > layout().centre.y);
        !crew.painted_in(at, Theme::RED).is_empty()
    };
    crew.flier.servos.trim_failed = true;
    crew.pass(0.3);
    assert!(plate(&crew), "with the autopilot off");
    crew.flier.send(Command::Afcs(AfcsKey::Autopilot));
    crew.flier.servos.pitch_effort = -0.9;
    crew.pass(0.3);
    assert!(plate(&crew) && crew.reads("TRIM DOWN", Theme::BLACK));
    crew.flier.suite.afcs.limit = Some(SpeedLimit::Minimum);
    crew.look();
    assert!(plate(&crew), "with the speed at its limit");
}

#[test]
fn ground_that_nothing_watches_is_told() {
    let mut crew = full();
    assert!(crew.words("TAWS N/A").is_empty());
    crew.flier.gps = false;
    crew.pass(3.0);
    assert!(crew.reads("TAWS N/A", Theme::YELLOW), "without a position");
    crew.flier.gps = true;
    crew.pass(3.0);
    assert!(crew.words("TAWS N/A").is_empty());
    let Crew {
        unit, flier, now, ..
    } = &mut crew;
    let frame = unit.draw(&flier.suite, &EmptyNavDb, *now).unwrap();
    let told = marks(&frame);
    let word = Shape::Word("TAWS N/A".to_owned());
    assert!(
        told.iter().any(|mark| mark.shape == word),
        "over ground not aboard"
    );
}

#[test]
fn envelope_protection_shows_its_limits_in_yellow_while_it_pushes() {
    let mut crew = full();
    let round = Rect::centred(layout().centre, 330.0, 300.0);
    let yellow = |crew: &Crew| {
        let mut marks = crew.painted_in(round, Theme::YELLOW);
        // The symbol of the aircraft is yellow too.
        marks.retain(|mark| mark.at.len() == 2 || mark.at.len() == 4);
        marks.len()
    };
    let usual = yellow(&crew);
    hold_attitude(&mut crew, 52.0, 3.0);
    assert_eq!(yellow(&crew) - usual, 4, "two bars at each side");
    hold_attitude(&mut crew, 0.0, 3.0);
    assert_eq!(yellow(&crew), usual);
    hold_attitude(&mut crew, 0.0, 26.0);
    assert_eq!(yellow(&crew) - usual, 4, "two chevrons of two legs");
}

#[test]
fn an_arrow_points_to_ground_out_of_the_view() {
    let mut crew = ridge(1_100.0, 90.0);
    let arrow = |crew: &Crew| {
        let word = crew.words("TERRAIN")[0].middle();
        let plate = Rect::centred(word, 118.0, 18.0);
        let mut heads = crew.painted_in(plate, Theme::BLACK);
        heads.retain(|mark| mark.shape == Shape::Filled && mark.at.len() == 3);
        heads.first().map(|mark| mark.middle().x < word.x)
    };
    assert_eq!(arrow(&crew), None);
    // The nose points far to the right of the way over the ground.
    crew.flier.fault = |sensed| {
        if let Some(heading) = sensed
            .attitude
            .as_mut()
            .and_then(|a| a.heading_deg.as_mut())
        {
            *heading += 85.0;
        }
    };
    crew.pass(0.3);
    assert_eq!(arrow(&crew), Some(true));
}
