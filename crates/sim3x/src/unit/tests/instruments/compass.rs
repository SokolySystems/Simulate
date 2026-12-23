//! The compass, the course needle, the bearing pointers and the accelerometer.

use sim_glass::{Rect, Theme, pt};

use sim3x_avionics::Command;
use sim3x_avionics::command::{NavCommand, Select};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::sensed::Sensed;
use sim3x_avionics::suite::fms::{CdiScale, FlightPhase, PlanCommand, PlanSource};
use sim3x_avionics::suite::nav::{BearingSource, NavSource};
use sim3x_avionics::suite::settings::GMeterView;

use super::super::album::instruments::approaching;
use super::super::painted::Shape;
use super::{Crew, card, faulty, follow_localizer, full, hold_attitude, layout, set_up};
use crate::unit::act::{Act, Entry, Popup};

#[test]
fn a_heading_in_doubt_is_yellow_and_one_lost_is_crossed() {
    let crew = full();
    let heading = format!("{:03.0}°", crew.flier.heading());
    assert!(crew.reads(&heading, Theme::WHITE));
    let crew = faulty(|sensed| {
        if let Some(attitude) = &mut sensed.attitude {
            attitude.heading_doubtful = true;
        }
    });
    assert!(crew.reads(&heading, Theme::YELLOW));
    let crew = faulty(|sensed| {
        if let Some(attitude) = &mut sensed.attitude {
            attitude.heading_deg = None;
        }
    });
    assert!(crew.reads("HDG", Theme::YELLOW));
    let above = pt(layout().compass.x, layout().compass.y - 160.0);
    let crossed = crew.painted_in(Rect::centred(above, 60.0, 32.0), Theme::RED);
    assert_eq!(crossed.len(), 2, "both arms of the cross");
}

fn without_heading(sensed: &mut Sensed) {
    if let Some(attitude) = &mut sensed.attitude {
        attitude.heading_deg = None;
    }
}

#[test]
fn a_card_turned_by_the_track_says_so_in_magenta() {
    let dashes = |crew: &Crew, colour| {
        let mut lines = crew.painted_in(card(), colour);
        let up = layout().compass.x;
        lines.retain(|mark| {
            mark.shape == Shape::Stroke && mark.at.iter().all(|at| (at.x - up).abs() < 0.5)
        });
        lines.len()
    };
    let mut crew = faulty(without_heading);
    let track = crew.flier.suite.flight.track_deg.unwrap();
    let words = format!("TRK {track:03.0}°");
    assert!(crew.reads(&words, Theme::MAGENTA));
    assert!(dashes(&crew, Theme::MAGENTA) >= 6 && dashes(&crew, Theme::WHITE) < 3);
    // The heading is back, and the figure over the card is the heading again.
    crew.flier.fault = |_| {};
    crew.pass(0.5);
    assert!(crew.words(&words).is_empty() && dashes(&crew, Theme::MAGENTA) == 0);
}

#[test]
fn an_aircraft_that_stands_still_has_no_track_to_turn_the_card_by() {
    let crew = faulty(|sensed| {
        without_heading(sensed);
        if let Some(fix) = &mut sensed.gps {
            fix.ground_speed_kt = 0.4;
        }
    });
    assert!(crew.words("W").is_empty() && crew.words("N").is_empty());
}

#[test]
fn a_plan_without_position_has_neither_course_nor_needle() {
    let mut crew = full();
    assert!(!crew.painted_in(card(), Theme::MAGENTA).is_empty());
    crew.flier.gps = false;
    crew.pass(3.0);
    assert!(crew.reads("___°", Theme::MAGENTA));
    let left: Vec<_> = crew
        .painted_in(card(), Theme::MAGENTA)
        .into_iter()
        .filter(|mark| !matches!(mark.shape, Shape::Word(_)))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let lost = crew.words("LOI")[0].clone();
    let source = crew.words("GPS")[0].middle();
    assert_eq!(lost.colour, Theme::YELLOW);
    // Under the source, in the place that says INT while the position is known.
    assert!(lost.middle().x == source.x && lost.middle().y > source.y);
}

#[test]
fn a_card_that_knows_no_direction_has_no_letters() {
    let north = |crew: &Crew| !crew.painted_in(card(), Theme::WHITE).is_empty();
    let mut crew = faulty(|sensed| sensed.attitude = None);
    assert_eq!(crew.words("W").len(), 1, "it turns with the track");
    crew.flier.gps = false;
    crew.pass(3.0);
    assert!(north(&crew), "the marks stay");
    assert!(crew.words("W").is_empty() && crew.words("N").is_empty());
}

#[test]
fn the_scale_has_two_decimals_and_the_phase_stands_right() {
    let mut crew = full();
    let centre = layout().compass;
    let phase = crew.words("TERM")[0].middle();
    assert!(phase.x > centre.x && phase.y < centre.y);
    crew.flier
        .send(Command::Plan(PlanCommand::Source(PlanSource::Internal)));
    crew.pass(0.5);
    assert!(crew.reads("INT", Theme::CYAN) && crew.reads("VFR", Theme::MAGENTA));
    assert!(crew.reads("1.25NM", Theme::MAGENTA));
    let wide = CdiScale::Fixed(FlightPhase::Enroute);
    crew.flier.send(Command::Plan(PlanCommand::Scale(wide)));
    crew.pass(0.5);
    assert!(crew.reads("5.00NM", Theme::MAGENTA));
}

#[test]
fn the_words_lie_over_the_dots_of_the_scale() {
    let crew = full();
    let painted = crew.painted();
    let word = painted
        .iter()
        .position(|mark| mark.shape == Shape::Word("GPS".to_owned()));
    let word = word.unwrap();
    let at = painted[word].middle();
    let ground = &painted[word - 1];
    let around = |mark: &super::super::painted::Mark| {
        let (left, right) = mark.at.iter().fold((f32::MAX, f32::MIN), |(l, r), at| {
            (l.min(at.x), r.max(at.x))
        });
        left < at.x && right > at.x
    };
    assert!(ground.shape == Shape::Filled && ground.colour.a > 220 && around(ground));
}

#[test]
fn a_distance_off_the_course_has_two_decimals() {
    let mut crew = full();
    let obs = PlanCommand::Obs(Some(75.0));
    crew.flier.send(Command::Plan(obs));
    crew.pass(0.5);
    let held = crew
        .words("OBS")
        .into_iter()
        .find(|w| w.colour == Theme::YELLOW);
    let (held, centre) = (held.unwrap().middle(), layout().compass);
    assert!(held.x > centre.x && held.y > centre.y, "in the lower right");
    let across = crew.flier.suite.nav.cdi.across_nm.unwrap().abs();
    assert!(crew.reads(&format!("{across:.2}"), Theme::MAGENTA));
}

#[test]
fn the_bearing_windows_name_the_source_and_the_distance() {
    let mut crew = full();
    let ring = |crew: &Crew| {
        let painted = crew.painted();
        let mut rings = painted.iter().filter(|mark| match mark.shape {
            Shape::Ring(radius) => radius > 60.0 && mark.at[0] == layout().compass,
            _ => false,
        });
        rings.next().is_some()
    };
    assert!(!ring(&crew));
    for (pointer, source) in [(0, BearingSource::Gps), (1, BearingSource::NearestAirport)] {
        let command = NavCommand::Bearing(pointer, source);
        crew.flier.send(Command::Nav(command));
    }
    crew.pass(0.5);
    assert!(ring(&crew));
    let bottom = layout().area.bottom() - 13.0;
    let left = Rect::centred(pt(layout().compass.x - 172.0, bottom), 180.0, 24.0);
    let right = Rect::centred(pt(layout().compass.x + 172.0, bottom), 180.0, 24.0);
    let words = |area| {
        let marks = crew.painted_in(area, Theme::WHITE);
        let words = marks.into_iter().filter_map(|mark| match mark.shape {
            Shape::Word(word) => Some(word),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    assert_eq!(words(left), ["GPS"]);
    let far = crew.flier.suite.nav.bearings[1].distance_nm.unwrap();
    assert_eq!(words(right), [format!("{far:.1}NM")]);
    // The hollow arrow points toward what it names.
    let arrow = crew.painted_in(right, Theme::CYAN);
    let arrow = arrow.iter().find(|mark| mark.shape == Shape::Outline);
    let tip = arrow.unwrap().at.iter().map(|at| at.x).fold(0.0, f32::max);
    assert!(tip < crew.words(&crew.flier.suite.nav.bearings[1].ident)[0].at[0].x);
}

#[test]
fn a_course_is_held_only_after_the_pilot_said_yes_and_entered_it() {
    let mut crew = full();
    let held = |crew: &Crew| crew.flier.suite.fms.obs_deg;
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Confirm { .. })));
    assert!(crew.lettered("Set OBS and hold?") > 0);
    assert_eq!(held(&crew), None);
    crew.tap_on(act_enters_obs);
    assert_eq!(held(&crew), None, "the keypad alone changes nothing");
    crew.enter("095");
    assert_eq!(held(&crew), Some(95.0));
    assert!(crew.reads("OBS", Theme::YELLOW) && crew.reads("095°", Theme::MAGENTA));
    // The waypoint's own bearing is filled in, and entered by the pilot.
    crew.tap(&Act::Enter(Entry::Obs));
    crew.tap_on(|act| matches!(act, Act::Fill(_)));
    assert_eq!(held(&crew), Some(95.0));
    crew.tap(&Act::Key(crate::unit::act::KeyCap::Enter));
    let suite = &crew.flier.suite;
    let bearing = suite.fms.guidance.unwrap().bearing_deg - suite.flight.variation_deg;
    assert!((held(&crew).unwrap() - bearing.rem_euclid(360.0)).abs() < 1.0);
    crew.tap(&Act::Enter(Entry::Obs));
    let release = Command::Plan(PlanCommand::Obs(None));
    crew.tap(&Act::SendClose(release));
    assert_eq!(held(&crew), None);
    assert!(crew.words("OBS").is_empty());
}

#[test]
fn a_bearing_pointer_has_its_ring_without_a_course() {
    let mut crew = full();
    crew.flier = Flier::at(270.0, 20.0, 90.0);
    crew.pass(0.5);
    let ring = |crew: &Crew| {
        let painted = crew.painted();
        let mut rings = painted.iter().filter(|mark| match mark.shape {
            Shape::Ring(radius) => radius > 60.0 && mark.at[0] == layout().compass,
            _ => false,
        });
        rings.next().is_some()
    };
    assert!(crew.flier.suite.fms.leg.is_none() && !ring(&crew));
    let station = NavCommand::Bearing(0, BearingSource::Vloc(0));
    crew.flier.send(Command::Nav(station));
    crew.pass(0.5);
    assert!(ring(&crew) && crew.reads("NAV1", Theme::WHITE));
}

fn act_enters_obs(act: &Act) -> bool {
    match act {
        Act::Enter(Entry::Obs) => true,
        Act::All(acts) => acts.iter().any(act_enters_obs),
        _ => false,
    }
}

#[test]
fn the_course_of_a_receiver_shows_before_it_is_followed() {
    let mut crew = approaching("I09", 9.0, 0.6, 2_000.0);
    let satellites = NavCommand::Source(NavSource::Gps);
    crew.flier.send(Command::Nav(satellites));
    crew.pass(0.5);
    let turned = |crew: &Crew| {
        let marks = crew.painted_in(card(), Theme::WHITE);
        let heads = marks.iter().filter(|mark| mark.shape == Shape::Outline);
        heads.filter(|mark| mark.at.len() == 3).count()
    };
    assert_eq!(turned(&crew), 1, "the white head of the localizer's course");
    follow_localizer(&mut crew);
    assert_eq!(crew.flier.suite.nav.source, NavSource::Vloc(0));
    assert_eq!(turned(&crew), 0);
    assert!(!crew.painted_in(card(), Theme::GREEN).is_empty());
}

#[test]
fn the_source_of_the_needle_is_chosen_in_the_options() {
    let mut crew = full();
    crew.open(Popup::PfdOptions);
    assert!(crew.lettered("CDI Source") > 0);
    let source = Command::Nav(NavCommand::Source(NavSource::Vloc(1)));
    crew.tap_on(|act| match act {
        Act::Open(Popup::Choices(choices)) => choices.title == "CDI Source",
        _ => false,
    });
    crew.tap_on(|act| sends(act, &source));
    assert_eq!(crew.flier.suite.nav.source, NavSource::Vloc(1));
}

fn sends(act: &Act, wanted: &Command) -> bool {
    match act {
        Act::Send(command) | Act::SendClose(command) => command == wanted,
        Act::All(acts) => acts.iter().any(|act| sends(act, wanted)),
        _ => false,
    }
}

#[test]
fn the_accelerometer_is_put_away_by_a_touch_until_it_is_called_again() {
    let mut crew = full();
    let shown = |crew: &Crew| crew.words("G UNITS").len();
    assert_eq!(shown(&crew), 0);
    hold_attitude(&mut crew, 70.0, 0.0);
    assert_eq!((shown(&crew), crew.words("PRESS TO RESET").len()), (1, 1));
    assert!(crew.words("W").is_empty(), "it is in the compass's place");
    assert!(crew.offers(|act| *act == Act::Enter(Entry::Heading)));
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.contains(&Act::PutGAway)));
    assert_eq!(shown(&crew), 0, "though the attitude lasts");
    assert_eq!(crew.words("W").len(), 1);
    hold_attitude(&mut crew, 0.0, 2.0);
    hold_attitude(&mut crew, 70.0, 0.0);
    assert_eq!(shown(&crew), 1);
}

#[test]
fn the_accelerometer_marks_its_extremes_in_white_until_reset() {
    let mut crew = full();
    set_up(&mut crew, |pfd| pfd.g_meter = GMeterView::On);
    hold_attitude(&mut crew, 60.0, 2.0);
    hold_attitude(&mut crew, 0.0, 2.0);
    let recorded = |crew: &Crew| crew.flier.suite.flight.g_extremes.unwrap();
    assert!(recorded(&crew)[1] > 1.9);
    let marks = |crew: &Crew| {
        let dial = Rect::centred(layout().compass, 262.0, 262.0);
        let marks = crew.painted_in(dial, Theme::WHITE);
        let shapes = marks.iter().filter(|m| m.shape == Shape::Filled);
        shapes.filter(|mark| mark.at.len() == 3).count()
    };
    assert_eq!(marks(&crew), 2);
    crew.open(Popup::Setup(crate::unit::act::Setup::Pfd));
    crew.tap_on(|act| sends(act, &Command::Select(Select::ResetG)));
    crew.unit.state.popups.clear();
    crew.look();
    assert!(recorded(&crew).iter().all(|g| (g - 1.0).abs() < 0.05));
}

#[test]
fn touching_the_attitude_opens_the_options() {
    let mut crew = full();
    let at = pt(layout().centre.x, layout().centre.y - 60.0);
    crew.finger(&[at]);
    assert_eq!(crew.top(), Some(&Popup::PfdOptions));
    // Without a position there is no course, yet the heading can still be set.
    let mut crew = full();
    crew.flier = Flier::at(270.0, 20.0, 90.0);
    crew.pass(0.5);
    assert!(crew.offers(|act| *act == Act::Enter(Entry::Heading)));
}
