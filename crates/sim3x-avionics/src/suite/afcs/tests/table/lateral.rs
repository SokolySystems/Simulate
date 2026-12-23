//! Courses captured, followed and lost, and what a change of the source does.

use super::*;

fn nav(flier: &mut Flier) {
    press(flier, &[AfcsKey::Autopilot, AfcsKey::Nav]);
}

#[test]
fn a_course_is_followed_until_its_source_is_gone() {
    check(&[
        row(
            "armed course met",
            321,
            beside_course,
            |f| {
                nav(f);
                press(f, &[AfcsKey::Heading]);
                f.send(Command::Select(Select::Heading(140.0)));
                until_lateral(f, 600.0, Lateral::Gps);
            },
            "AP | GPS* | PIT [ALTS]",
        ),
        row(
            "position lost",
            323,
            on_course,
            |f| {
                nav(f);
                f.gps = false;
                f.fly(0.1);
            },
            "AP | GPS! ROL | PIT [ALTS]",
        ),
        row(
            "navigation again after the loss",
            303,
            on_course,
            |f| {
                nav(f);
                f.gps = false;
                f.fly(0.5);
                f.gps = true;
                f.fly(0.5);
                press(f, &[AfcsKey::Nav]);
                f.fly(0.1);
            },
            "AP | GPS | PIT [ALTS]",
        ),
        row(
            "plan deleted",
            323,
            on_course,
            |f| {
                nav(f);
                f.send(Command::Plan(PlanCommand::Clear));
                f.fly(0.1);
            },
            "AP | GPS! ROL | PIT [ALTS]",
        ),
        row(
            "source changed by hand",
            322,
            on_course,
            |f| {
                nav(f);
                choose(f, NavSource::Vloc(0));
                f.fly(0.1);
            },
            "AP | GPS! ROL | PIT [ALTS]",
        ),
    ]);
}

#[test]
fn a_station_is_followed_until_it_is_gone() {
    check(&[
        row(
            "on the radial",
            321,
            on_radial,
            nav,
            "AP | VOR | PIT [ALTS]",
        ),
        row(
            "beside the radial",
            321,
            on_radial,
            |f| {
                f.send(Command::Select(Select::TurnCourse(9)));
                nav(f);
            },
            "AP | [VOR] ROL | PIT [ALTS]",
        ),
        row(
            "signal lost",
            323,
            on_radial,
            |f| {
                nav(f);
                f.fault = |sensed| sensed.nav = [None, None];
                f.fly(0.1);
            },
            "AP | [VOR] VOR! ROL | PIT [ALTS]",
        ),
        row(
            "signal back",
            323,
            on_radial,
            |f| {
                nav(f);
                f.fault = |sensed| sensed.nav = [None, None];
                f.fly(2.0);
                f.fault = |_| {};
                f.fly(0.1);
            },
            "AP | VOR* | PIT [ALTS]",
        ),
    ]);
}

#[test]
fn another_station_is_a_course_of_its_own() {
    check(&[
        row(
            "another station tuned",
            322,
            on_radial,
            |f| {
                nav(f);
                tune(f, 113_000);
                f.fly(0.1);
            },
            "AP | [VOR] VOR! ROL | PIT [ALTS]",
        ),
        row(
            "the other receiver chosen",
            322,
            on_radial,
            |f| {
                nav(f);
                choose(f, NavSource::Vloc(1));
                f.fly(0.1);
            },
            "AP | [VOR] VOR! ROL | PIT [ALTS]",
        ),
        row(
            "satellites chosen",
            322,
            on_radial,
            |f| {
                nav(f);
                choose(f, NavSource::Gps);
                f.fly(0.1);
            },
            "AP | [VOR] VOR! ROL | PIT [ALTS]",
        ),
        row(
            "position lost",
            325,
            on_radial,
            |f| {
                nav(f);
                f.gps = false;
                f.fly(0.1);
            },
            "AP | [VOR] VOR! ROL | PIT [ALTS]",
        ),
    ]);
}

#[test]
fn heading_and_track_need_a_heading_and_a_track() {
    check(&[
        row(
            "heading lost",
            303,
            cruise,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Heading]);
                f.fault = |sensed| {
                    if let Some(attitude) = &mut sensed.attitude {
                        attitude.heading_deg = None;
                    }
                };
                f.fly(0.1);
            },
            "AP | HDG! ROL | PIT [ALTS]",
        ),
        row(
            "track lost",
            303,
            cruise,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Track]);
                f.gps = false;
                f.fly(0.1);
            },
            "AP | TRK! ROL | PIT [ALTS]",
        ),
        row(
            "ten seconds later",
            303,
            cruise,
            |f| {
                press(f, &[AfcsKey::Autopilot, AfcsKey::Track]);
                f.gps = false;
                f.fly(10.5);
            },
            "AP | ROL | PIT [ALTS]",
        ),
    ]);
}
