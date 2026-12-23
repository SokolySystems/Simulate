//! Localizers, their back courses, glide slopes and glidepaths.

use alloc::string::String;

use super::*;
use crate::navdata::FixRole;
use crate::sensed::{NavGuidance, Sensed};

fn approach(flier: &mut Flier) {
    press(
        flier,
        &[AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach],
    );
}

/// The receiver's approach flown on the satellite course until the source changes itself.
fn inbound() -> Flier {
    let mut flier = Flier::at(270.0, 36.0, 90.0);
    flier.altitude_ft = 2_000.0;
    select_altitude(&mut flier, 5_000.0);
    tune(&mut flier, LOCALIZER_KHZ);
    load(&mut flier, "I09");
    flier.send(Command::Plan(PlanCommand::ActivateApproach));
    flier.fly(0.2);
    flier
}

/// The satellite approach, within one dot of its course.
fn satellite() -> Flier {
    let mut flier = Flier::at(270.0, 36.0, 90.0);
    flier.altitude_ft = 2_000.0;
    select_altitude(&mut flier, 5_000.0);
    load(&mut flier, "R09");
    flier.send(Command::Plan(PlanCommand::ActivateApproach));
    flier.fly(0.2);
    flier
}

#[test]
fn a_localizer_is_flown_the_way_it_is_met() {
    let navigate: fn(&mut Flier) = |f| press(f, &[AfcsKey::Autopilot, AfcsKey::Nav]);
    check(&[
        row(
            "front course",
            328,
            on_localizer,
            navigate,
            "AP | LOC | PIT [ALTS]",
        ),
        row(
            "away from the runway",
            328,
            || at_localizer(270.0, 9.0, 270.0),
            navigate,
            "AP | BC | PIT [ALTS]",
        ),
        row(
            "armed ahead of it",
            328,
            || at_localizer(278.0, 9.0, 130.0),
            navigate,
            "AP | [LOC] ROL | PIT [ALTS]",
        ),
        row(
            "armed for the front course and met on the back course",
            328,
            || at_localizer(290.0, 12.0, 230.0),
            |f| {
                // Armed on a heading to the front course, met on one to the back course.
                f.heading_true = 130.0;
                f.fly(0.1);
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav]);
                f.heading_true = 230.0;
                until_lateral(f, 400.0, Lateral::BackCourse);
            },
            "AP | BC* | PIT [ALTS]",
        ),
        row(
            "position lost",
            321,
            on_localizer,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav]);
                f.gps = false;
                f.fly(0.1);
            },
            "AP | LOC! ROL | PIT [ALTS]",
        ),
    ]);
}

#[test]
fn a_glide_slope_follows_its_localizer() {
    check(&[
        row(
            "on the course",
            329,
            on_localizer,
            approach,
            "AP | LOC | ALT [GS]",
        ),
        row(
            "beside the course",
            329,
            || at_localizer(278.0, 9.0, 130.0),
            approach,
            "AP | [LOC] ROL | ALT [GS]",
        ),
        row(
            "slope reached",
            316,
            on_localizer,
            |f| {
                approach(f);
                until_vertical(f, 300.0, Vertical::Glideslope);
            },
            "AP | LOC | GS*",
        ),
        row(
            "slope reached beside the course",
            322,
            || at_localizer(282.0, 7.5, 90.0),
            |f| {
                approach(f);
                until_vertical(f, 120.0, Vertical::Glideslope);
            },
            "AP | [LOC] ROL | ALT [GS]",
        ),
    ]);
}

#[test]
fn a_glide_slope_is_given_up_or_lost() {
    check(&[
        row(
            "navigation once",
            330,
            on_localizer,
            |f| {
                approach(f);
                press(f, &[AfcsKey::Nav]);
            },
            "AP | LOC | ALT",
        ),
        row(
            "navigation twice",
            330,
            on_localizer,
            |f| {
                approach(f);
                press(f, &[AfcsKey::Nav, AfcsKey::Nav]);
            },
            "AP | ROL | ALT",
        ),
        row(
            "heading takes the slope off too",
            330,
            on_localizer,
            |f| {
                approach(f);
                press(f, &[AfcsKey::Heading]);
            },
            "AP | HDG | ALT",
        ),
        row(
            "slope lost",
            331,
            on_localizer,
            |f| {
                approach(f);
                until_vertical(f, 300.0, Vertical::Glideslope);
                f.fly(11.0);
                f.fault = |sensed| {
                    if let Some(signal) = &mut sensed.nav[0]
                        && let NavGuidance::Localizer { up_deg, .. } = &mut signal.guidance
                    {
                        *up_deg = None;
                    }
                };
                f.fly(0.1);
            },
            "AP | LOC | GS! PIT [ALTS]",
        ),
        row(
            "localizer lost",
            331,
            on_localizer,
            |f| {
                approach(f);
                until_vertical(f, 300.0, Vertical::Glideslope);
                f.fly(11.0);
                f.fault = |sensed| sensed.nav = [None, None];
                f.fly(0.1);
            },
            "AP | LOC! ROL | GS! PIT [ALTS]",
        ),
    ]);
}

/// The whole approach asked for while the satellite course still leads.
fn approach_from_afar(flier: &mut Flier) {
    press(flier, &[AfcsKey::Autopilot, AfcsKey::Nav]);
    press(flier, &[AfcsKey::Altitude, AfcsKey::Approach]);
}

#[test]
fn the_source_changes_itself_on_the_way_in() {
    check(&[
        row(
            "approach armed on the satellite course",
            322,
            inbound,
            approach_from_afar,
            "AP | [LOC] GPS | ALT [GS]",
        ),
        row(
            "the approach given up before the source changes",
            296,
            inbound,
            |f| {
                approach_from_afar(f);
                press(f, &[AfcsKey::Nav]);
            },
            "AP | [LOC] GPS | ALT",
        ),
        row(
            "and navigation pressed again",
            296,
            inbound,
            |f| {
                approach_from_afar(f);
                press(f, &[AfcsKey::Nav, AfcsKey::Nav]);
            },
            "AP | GPS | ALT",
        ),
    ]);
}

#[test]
fn the_localizer_takes_over_from_the_satellite_course() {
    check(&[
        row(
            "navigation only, and the source changes",
            322,
            inbound,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::Altitude]);
                f.fly_until(1_500.0, |f| f.suite.nav.switched_itself);
                f.fly(0.1);
                until_lateral(f, 60.0, Lateral::Localizer);
            },
            "AP | LOC* | ALT",
        ),
        row(
            "navigation once, after the source has changed",
            296,
            inbound,
            |f| given_up(f, &[AfcsKey::Nav]),
            "AP | GPS | ALT",
        ),
        row(
            "navigation twice, after the source has changed",
            302,
            inbound,
            |f| given_up(f, &[AfcsKey::Nav, AfcsKey::Nav]),
            "AP | ROL | ALT",
        ),
        row(
            "final fix crossed beside the localizer",
            322,
            inbound,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::Altitude]);
                f.fault = beside_localizer;
                until_lateral(f, 1_500.0, Lateral::Roll);
            },
            "AP | GPS! ROL | ALT",
        ),
        row(
            "source changed back by hand",
            322,
            inbound,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::Altitude]);
                until_lateral(f, 1_500.0, Lateral::Localizer);
                choose(f, NavSource::Gps);
                f.fly(0.1);
            },
            "AP | LOC! ROL | ALT",
        ),
    ]);
}

#[test]
fn a_glidepath_follows_its_satellite_course() {
    check(&[
        row("armed", 329, satellite, approach, "AP | GPS | ALT [GP]"),
        row(
            "path reached",
            316,
            satellite,
            |f| {
                approach(f);
                until_vertical(f, 1_500.0, Vertical::Glidepath);
            },
            "AP | GPS | GP*",
        ),
        row(
            "path reached while the plan waits on a course of the crew's",
            316,
            satellite,
            |f| {
                f.altitude_ft = 1_500.0;
                approach(f);
                let last = Some(FixRole::MissedApproachPoint);
                let end = |f: &Flier| f.suite.fms.leg.as_ref().map(|leg| leg.to.role);
                assert!(f.fly_until(1_500.0, |f| end(f) == last));
                f.send(Command::Plan(PlanCommand::Obs(Some(101.0))));
                f.fly(120.0);
            },
            "AP | GPS | ALT [GP]",
        ),
        row(
            "navigation once",
            329,
            satellite,
            |f| {
                approach(f);
                press(f, &[AfcsKey::Nav]);
            },
            "AP | GPS | ALT",
        ),
        row(
            "go around",
            299,
            satellite,
            |f| {
                approach(f);
                until_vertical(f, 1_500.0, Vertical::Glidepath);
                press(f, &[AfcsKey::TakeoffGoAround]);
                f.fly(0.1);
            },
            "AP | GA | GA [ALTS]",
        ),
        row(
            "approach again",
            302,
            satellite,
            |f| {
                approach(f);
                press(f, &[AfcsKey::Approach]);
            },
            "AP | ROL | ALT",
        ),
        row(
            "approach without a path while on the course",
            301,
            on_course,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::Approach]);
                f.fly(0.1);
            },
            "AP | GPS | PIT [ALTS]",
        ),
    ]);
}

fn flown_to(flier: &Flier) -> (String, FixRole) {
    let leg = flier.suite.fms.leg.as_ref().unwrap();
    (leg.to.point.ident.clone(), leg.to.role)
}

#[test]
fn going_around_from_an_approach_flies_its_missed_approach() {
    let mut by_satellites = satellite();
    approach(&mut by_satellites);
    until_vertical(&mut by_satellites, 1_500.0, Vertical::Glidepath);
    let mut by_radio = inbound();
    approach_from_afar(&mut by_radio);
    until_vertical(&mut by_radio, 1_500.0, Vertical::Glideslope);
    for mut flier in [by_satellites, by_radio] {
        press(&mut flier, &[AfcsKey::TakeoffGoAround]);
        assert_eq!(flown_to(&flier).1, FixRole::Missed);
        // Again on the way out it does not begin anew.
        flier.fly_until(900.0, |f| flown_to(f).1 != FixRole::Missed);
        let before = flown_to(&flier);
        press(&mut flier, &[AfcsKey::TakeoffGoAround]);
        assert_eq!(flown_to(&flier), before);
    }
}

#[test]
fn going_around_on_the_way_to_an_approach_leaves_the_plan_alone() {
    let mut flier = on_course();
    load(&mut flier, "I09");
    flier.fly(0.2);
    assert!(flier.suite.fms.approach().is_some());
    let before = flown_to(&flier);
    press(&mut flier, &[AfcsKey::Autopilot, AfcsKey::TakeoffGoAround]);
    assert_eq!(flier.suite.afcs.lateral, Lateral::GoAround);
    assert_eq!(flown_to(&flier), before);
}

/// Presses `keys` as soon as the localizer is armed by the source changing itself.
fn given_up(flier: &mut Flier, keys: &[AfcsKey]) {
    press(
        flier,
        &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::Altitude],
    );
    // Too far beside it to be captured yet.
    flier.fault = beside_localizer;
    flier.fly_until(1_500.0, |f| f.suite.nav.switched_itself);
    flier.fly(0.1);
    assert_eq!(flier.suite.afcs.lateral_armed, Some(Lateral::Localizer));
    press(flier, keys);
    flier.fly(1.0);
}

fn beside_localizer(sensed: &mut Sensed) {
    if let Some(signal) = &mut sensed.nav[0]
        && let NavGuidance::Localizer { right_deg, .. } = &mut signal.guidance
    {
        *right_deg = 2.4;
    }
}
