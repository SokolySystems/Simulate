//! Airspeed, altitude, vertical speed and the deviation beside them.

use sim_glass::{Theme, pt};

use sim3x_avionics::Command;
use sim3x_avionics::command::{Select, VnavCommand};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::sensed::NavGuidance;
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::album::instruments::approaching;
use super::super::painted::Shape;
use super::{Crew, follow_localizer, full, layout, set_up};
use crate::unit::act::{Act, Entry, KeyCap, NumberFor, Popup};
use crate::unit::painter::SCREEN;
use crate::unit::pfd::Layout;
use crate::unit::{data_bar, eis};

#[test]
fn a_parked_airspeed_tape_lists_the_reference_speeds() {
    let mut crew = full();
    crew.flier.fault = |sensed| {
        if let Some(air) = &mut sensed.air {
            air.ias_kt = 29.0;
        }
    };
    crew.pass(1.0);
    assert_eq!(crew.words("--").len(), 1);
    let tape = layout().airspeed;
    let mut last = 0.0;
    let mut flags = crew.flier.suite.aircraft.flags.clone();
    flags.sort_by(|a, b| b.kt.total_cmp(&a.kt));
    for flag in flags {
        let value = crew.words(&format!("{:.0}", flag.kt));
        let listed = value.iter().find(|word| word.colour == Theme::CYAN);
        let at = listed.unwrap().middle();
        assert!(tape.contains(at) && at.y > last, "{}", flag.letter);
        last = at.y;
    }
    crew.flier.fault = |sensed| {
        if let Some(air) = &mut sensed.air {
            air.ias_kt = 31.0;
        }
    };
    crew.pass(1.0);
    assert!(crew.words("--").is_empty() && !crew.reads("105", Theme::CYAN));
}

#[test]
fn the_figure_the_altitude_bug_is_on_is_cyan() {
    let mut crew = full();
    crew.flier.send(Command::Select(Select::Altitude(3_100.0)));
    crew.pass(0.2);
    let tape = layout().altitude;
    let figures = |crew: &Crew, colour| {
        let marks = crew.painted_in(tape, colour);
        let words = marks.into_iter().filter_map(|mark| match mark.shape {
            Shape::Word(word) => Some(word),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    assert_eq!(figures(&crew, Theme::CYAN), ["3", "100"]);
    assert!(figures(&crew, Theme::WHITE).contains(&"900".to_owned()));
}

#[test]
fn the_altitude_tape_shows_four_hundred_feet() {
    let mut crew = full();
    crew.flier.altitude_ft = 3_000.0;
    crew.pass(0.1);
    let y = |text: &str| {
        let words = crew.words(text);
        let on_tape = words.iter().find(|w| layout().altitude.contains(w.at[0]));
        on_tape.map(|word| word.middle().y)
    };
    let apart = y("900").unwrap() - y("100").unwrap();
    let shown_ft = layout().altitude.h / (apart / 200.0);
    assert!((shown_ft - 400.0).abs() < 1.0, "{shown_ft}");
}

#[test]
fn set_to_current_fills_in_what_enter_then_takes() {
    let mut crew = full();
    crew.flier.send(Command::Select(Select::Altitude(5_000.0)));
    crew.pass(0.1);
    crew.tap(&Act::Enter(Entry::Altitude));
    crew.tap_on(|act| matches!(act, Act::Fill(_)));
    assert!((crew.flier.suite.selections.altitude_ft - 5_000.0).abs() < 0.1);
    assert!(matches!(crew.top(), Some(Popup::Pad(_))));
    crew.tap(&Act::Key(KeyCap::Enter));
    assert!((crew.flier.suite.selections.altitude_ft - 3_000.0).abs() < 11.0);
    assert_eq!(crew.top(), None);
}

#[test]
fn the_minimums_change_colour_as_they_near_and_rearm_above() {
    let mut crew = full();
    assert_eq!(crew.words("____").len(), 1, "none is set yet");
    crew.flier
        .send(Command::Select(Select::Minimums(Some(2_500.0))));
    crew.flier.fault = |sensed| {
        if let Some(air) = &mut sensed.air {
            air.vs_fpm = -500.0;
        }
    };
    let mut colour_at = |altitude_ft: f64| {
        crew.flier.altitude_ft = altitude_ft;
        crew.pass(0.3);
        crew.words("2500")[0].colour
    };
    assert_eq!(colour_at(2_700.0), Theme::CYAN);
    assert_eq!(colour_at(2_590.0), Theme::WHITE);
    assert_eq!(colour_at(2_495.0), Theme::YELLOW);
    assert_eq!(colour_at(2_545.0), Theme::YELLOW);
    assert_eq!(colour_at(2_555.0), Theme::WHITE);
    assert_eq!(colour_at(2_645.0), Theme::WHITE);
    assert_eq!(colour_at(2_655.0), Theme::CYAN);
}

#[test]
fn an_altitude_left_colours_only_the_selected_one() {
    let mut crew = full();
    crew.pass(1.0);
    crew.flier.altitude_ft = 3_260.0;
    crew.pass(7.0);
    let above = layout().altitude;
    let plate = sim_glass::Rect::new(above.x, above.y - 28.0, above.w, 28.0);
    assert!(!crew.painted_in(plate, Theme::YELLOW).is_empty());
    let beside = pt(above.right() - 40.0, layout().centre.y);
    let digits = sim_glass::Rect::centred(beside, 60.0, 50.0);
    assert!(crew.painted_in(digits, Theme::YELLOW).is_empty());
}

fn without_glide_slope(sensed: &mut sim3x_avionics::sensed::Sensed) {
    for signal in sensed.nav.iter_mut().flatten() {
        if let NavGuidance::Localizer { up_deg, .. } = &mut signal.guidance {
            *up_deg = None;
        }
    }
}

#[test]
fn a_localizer_without_its_glide_slope_says_so() {
    let mut crew = approaching("I09", 9.0, 0.0, 1_900.0);
    follow_localizer(&mut crew);
    assert!(!crew.reads("GS", Theme::YELLOW));
    crew.flier.fault = without_glide_slope;
    crew.pass(0.5);
    assert!(crew.reads("NO", Theme::YELLOW) && crew.reads("GS", Theme::YELLOW));
}

#[test]
fn a_glidepath_no_longer_good_enough_says_so_past_the_final_fix() {
    let mut crew = approaching("R09", 5.0, 0.0, 1_500.0);
    assert!(crew.reads("LPV", Theme::MAGENTA) && !crew.reads("GP", Theme::YELLOW));
    crew.flier.fault = |sensed| {
        if let Some(fix) = &mut sensed.gps {
            fix.augmented = false;
        }
    };
    crew.pass(0.5);
    assert!(crew.reads("NO", Theme::YELLOW) && crew.reads("GP", Theme::YELLOW));
    assert!(crew.reads("LNAV", Theme::MAGENTA));
}

/// How often a mark in `colour` with `corners` corners stands on the deviation scale.
fn on_scale(crew: &Crew, colour: sim_glass::Rgba8, corners: usize) -> usize {
    let at = layout();
    let middle = pt(at.altitude.x - 17.0, at.centre.y);
    let scale = sim_glass::Rect::centred(middle, 26.0, 180.0);
    let marks = crew.painted_in(scale, colour);
    let shapes = marks.iter().filter(|mark| mark.at.len() == corners);
    shapes.count()
}

/// Down to the runway at 800 feet a mile and a half before it.
fn descend_beside(crew: &mut Crew) {
    let profile = VnavProfile {
        waypoint: "RW09".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 800.0,
        above_waypoint: false,
        before_nm: 2.0,
    };
    crew.flier
        .send(Command::Vnav(VnavCommand::Set(Some(profile))));
    crew.pass(1.0);
}

#[test]
fn a_descent_and_a_glide_slope_show_beside_each_other() {
    let mut crew = approaching("I09", 8.5, 0.0, 2_300.0);
    follow_localizer(&mut crew);
    assert_eq!(on_scale(&crew, Theme::GREEN, 4), 1, "the diamond");
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 0);
    descend_beside(&mut crew);
    assert_eq!(on_scale(&crew, Theme::GREEN, 4), 1);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 1, "the chevron");
}

#[test]
fn a_glidepath_is_a_diamond_white_while_only_previewed() {
    let mut crew = approaching("R09", 14.0, 0.0, 2_400.0);
    assert_eq!(on_scale(&crew, Theme::WHITE, 4), 1);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 4), 0);
    crew = approaching("R09", 5.0, 0.0, 1_500.0);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 4), 1);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 0, "no chevron");
}

#[test]
fn a_descent_goes_two_hundred_feet_above_its_end() {
    let mut crew = approaching("R09", 8.5, 0.0, 2_300.0);
    descend_beside(&mut crew);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 1);
    crew.flier.altitude_ft = 990.0;
    crew.pass(0.2);
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 0);
}

#[test]
fn a_descent_can_be_set_up_on_a_course_direct_to_a_point() {
    let mut crew = full();
    crew.flier = Flier::at(270.0, 9.0, 90.0);
    crew.flier.altitude_ft = 3_000.0;
    crew.pass(0.3);
    crew.open(Popup::Vnav);
    assert_eq!(crew.words("No active flight plan").len(), 1);
    crew.unit.state.popups.clear();
    let field = crew.flier.world.named("KTST", crew.flier.at).remove(0);
    let direct = PlanCommand::DirectTo(Box::new(field), None);
    crew.flier.send(Command::Plan(direct));
    crew.pass(0.3);
    assert!(crew.flier.suite.fms.plan.points.is_empty());
    crew.open(Popup::Vnav);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::VnavAltitude)));
    crew.enter("800");
    crew.unit.state.popups.clear();
    crew.pass(0.3);
    let profile = crew.flier.suite.vnav.profile.clone().unwrap();
    assert_eq!(
        (profile.waypoint.as_str(), profile.altitude_ft),
        ("KTST", 800.0)
    );
    assert!(crew.flier.suite.vnav.path.is_some(), "it leads there");
    // Five miles before the field and 2200 feet lower are too near for 500 feet a minute:
    // the descent has begun.
    assert_eq!(on_scale(&crew, Theme::MAGENTA, 3), 1, "{profile:?}");
}

/// The cyan figure close above `at`.
fn figure_above(crew: &Crew, at: sim_glass::Rect) -> Option<String> {
    let above = sim_glass::Rect::new(at.x, at.y - 24.0, at.w.max(50.0), 24.0);
    let marks = crew.painted_in(above, Theme::CYAN);
    let mut words = marks.into_iter().filter_map(|mark| match mark.shape {
        Shape::Word(word) if word != "KT" => Some(word),
        _ => None,
    });
    words.next()
}

#[test]
fn the_speed_the_director_holds_stands_above_its_scale() {
    let mut crew = full();
    let scales = |crew: &Crew| {
        // The true airspeed stands between the tape and the figure.
        let tape = layout().airspeed;
        let over_tas = sim_glass::Rect::new(tape.x, tape.y - 28.0, tape.w, 1.0);
        (
            figure_above(crew, over_tas),
            figure_above(crew, layout().vertical),
        )
    };
    assert_eq!(scales(&crew), (None, None));
    // Far above, so that the altitude is not captured meanwhile.
    crew.flier.send(Command::Select(Select::Altitude(9_000.0)));
    for key in [AfcsKey::Director, AfcsKey::VerticalSpeed] {
        crew.flier.send(Command::Afcs(key));
    }
    crew.flier.suite.afcs.reference.vs_fpm = -400.0;
    crew.look();
    assert_eq!(scales(&crew), (None, Some("400".to_owned())));
    crew.flier.send(Command::Afcs(AfcsKey::Airspeed));
    crew.flier.suite.afcs.reference.ias_kt = 92.0;
    crew.look();
    assert_eq!(scales(&crew), (Some("92".to_owned()), None));
    // Round gauges say the same.
    set_up(&mut crew, |pfd| pfd.round_gauges = true);
    crew.flier.suite.afcs.reference.ias_kt = 92.0;
    crew.look();
    assert!(crew.reads("92", Theme::CYAN));
    crew.flier.send(Command::Afcs(AfcsKey::VerticalSpeed));
    crew.flier.suite.afcs.reference.vs_fpm = -400.0;
    crew.look();
    assert!(!crew.reads("92", Theme::CYAN) && crew.reads("-400", Theme::CYAN));
}

#[test]
fn beside_a_page_the_vertical_speed_is_an_arrow_without_a_figure() {
    let climbing = |crew: &mut Crew| {
        crew.flier.fault = |sensed| {
            if let Some(air) = &mut sensed.air {
                air.vs_fpm = 900.0;
            }
        };
        crew.pass(0.3);
    };
    // Marks right of the altitude tape and level with the arrow of a climb of 900.
    let mut split = Crew::aboard();
    climbing(&mut split);
    let (_, rest) = SCREEN.split_top(data_bar::HEIGHT);
    let pane = rest.split_left(eis::WIDTH).1.split_left(562.0).0;
    let at = Layout::new(pane);
    let above = sim_glass::Rect::new(at.vertical.x, at.vertical.y, 60.0, at.vertical.h / 2.0);
    let arrows = split.painted_in(above, Theme::WHITE);
    let arrow = arrows.iter().find(|mark| mark.shape == Shape::Filled);
    let corners = &arrow.unwrap().at;
    assert!(corners.len() == 3 && corners.iter().all(|corner| pane.contains(*corner)));
    assert!(
        split
            .words("900")
            .iter()
            .all(|word| !above.contains(word.at[0]))
    );
    // The whole screen has room for it.
    let mut whole = full();
    climbing(&mut whole);
    let beside = |word: &&super::super::painted::Mark| word.at[0].x > layout().vertical.x;
    assert_eq!(whole.words("900").iter().filter(beside).count(), 1);
}

#[test]
fn a_descent_can_end_after_its_waypoint() {
    let mut crew = approaching("R09", 11.0, 0.0, 2_300.0);
    descend_beside(&mut crew);
    let before = |crew: &Crew| {
        let profile = crew.flier.suite.vnav.profile.as_ref();
        profile.unwrap().before_nm
    };
    crew.open(Popup::Vnav);
    let sides = |act: &Act| match act {
        Act::Open(Popup::Choices(choices)) => choices.title == "Before / After",
        _ => false,
    };
    crew.tap_on(sides);
    crew.tap_on(|act| {
        let Act::SendClose(Command::Vnav(VnavCommand::Set(Some(profile)))) = act else {
            return false;
        };
        profile.before_nm < 0.0
    });
    assert!((before(&crew) + 2.0).abs() < 1e-9);
    crew.unit.state.popups.clear();
    // The number keeps the side the pilot chose.
    crew.open(Popup::Vnav);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::VnavBefore)));
    crew.enter("3");
    assert!((before(&crew) + 3.0).abs() < 1e-9, "{}", before(&crew));
}
