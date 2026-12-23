//! The autopilot is disconnected, by the crew or by a failure.

use super::*;
use crate::suite::afcs::Disconnect;
use crate::suite::alerts::Sound;

fn engaged() -> Flier {
    let mut flier = cruise();
    press(
        &mut flier,
        &[AfcsKey::Autopilot, AfcsKey::Heading, AfcsKey::Altitude],
    );
    flier.fly(0.1);
    flier
}

fn without_servos(flier: &mut Flier) {
    flier.servos.available = false;
    flier.fly(0.1);
}

fn without_air_data(flier: &mut Flier) {
    flier.fault = |sensed| sensed.air = None;
    flier.fly(0.1);
}

fn without_attitude(flier: &mut Flier) {
    flier.fault = |sensed| sensed.attitude = None;
    flier.fly(0.1);
}

#[test]
fn the_crew_disconnects_the_autopilot() {
    check(&[
        row(
            "by its key",
            299,
            engaged,
            |f| press(f, &[AfcsKey::Autopilot]),
            "yellow AP | HDG | ALT",
        ),
        row(
            "by the button on the yoke",
            299,
            engaged,
            |f| press(f, &[AfcsKey::Disconnect]),
            "yellow AP | HDG | ALT",
        ),
        row(
            "by the electric trim switch",
            299,
            engaged,
            |f| {
                f.servos.trim_switch = true;
                f.fly(0.1);
            },
            "yellow AP | HDG | ALT",
        ),
        row(
            "acknowledged by the button",
            299,
            engaged,
            |f| press(f, &[AfcsKey::Disconnect, AfcsKey::Disconnect]),
            " | HDG | ALT",
        ),
        row(
            "acknowledged by a touch",
            299,
            engaged,
            |f| press(f, &[AfcsKey::Disconnect, AfcsKey::Acknowledge]),
            " | HDG | ALT",
        ),
        row(
            "five seconds later",
            299,
            engaged,
            |f| {
                press(f, &[AfcsKey::Disconnect]);
                f.fly(5.1);
            },
            " | HDG | ALT",
        ),
        row(
            "a touch that comes after it was engaged again",
            299,
            engaged,
            |f| {
                press(
                    f,
                    &[
                        AfcsKey::Disconnect,
                        AfcsKey::Autopilot,
                        AfcsKey::Acknowledge,
                    ],
                );
            },
            "AP | HDG | ALT",
        ),
    ]);
}

#[test]
fn a_failure_disconnects_the_autopilot() {
    check(&[
        row("servos", 300, engaged, without_servos, "red AP | HDG | ALT"),
        row(
            "servos, a minute later",
            300,
            engaged,
            |f| {
                without_servos(f);
                f.fly(60.0);
            },
            "red AP | HDG | ALT",
        ),
        row(
            "servos, acknowledged",
            349,
            engaged,
            |f| {
                without_servos(f);
                press(f, &[AfcsKey::Acknowledge]);
            },
            "crossed AP | HDG | ALT",
        ),
        row(
            "air data",
            303,
            engaged,
            without_air_data,
            "red AP | HDG | ALT! PIT",
        ),
        row(
            "air data back",
            303,
            engaged,
            |f| {
                without_air_data(f);
                f.fault = |_| {};
                press(f, &[AfcsKey::Acknowledge]);
                f.fly(11.0);
            },
            " | HDG | PIT [ALTS]",
        ),
        row("attitude", 303, engaged, without_attitude, "red AP"),
    ]);
}

#[test]
fn without_an_attitude_there_is_no_director() {
    check(&[
        row(
            "attitude, acknowledged",
            349,
            engaged,
            |f| {
                without_attitude(f);
                press(f, &[AfcsKey::Disconnect]);
            },
            "AFCS",
        ),
        row(
            "director key without an attitude",
            303,
            engaged,
            |f| {
                without_attitude(f);
                press(f, &[AfcsKey::Acknowledge, AfcsKey::Director]);
            },
            "AFCS",
        ),
        row(
            "autopilot key without air data",
            300,
            cruise,
            |f| {
                without_air_data(f);
                press(f, &[AfcsKey::Autopilot]);
            },
            "",
        ),
        row(
            "before the test of the servos is over",
            294,
            cruise,
            |f| {
                f.uptime_s = 2.0;
                f.fly(0.1);
                press(f, &[AfcsKey::Autopilot]);
            },
            "PFT",
        ),
    ]);
}

/// The number of the newest tone of the yaw damper.
fn last_tone(flier: &Flier) -> Option<u32> {
    let sounds = flier.suite.alerts.sounds.iter();
    let tones = sounds.filter(|(_, sound)| *sound == Sound::YawDamper);
    tones.map(|(number, _)| *number).max()
}

#[test]
fn the_yaw_damper_outlives_the_autopilot() {
    use super::super::super::YawDamperStatus;
    let mut flier = cruise();
    flier.suite.aircraft.autopilot.yaw_damper = true;
    press(&mut flier, &[AfcsKey::Autopilot, AfcsKey::Autopilot]);
    assert_eq!(flier.suite.afcs.yaw_status(), YawDamperStatus::Engaged);
    assert_eq!(last_tone(&flier), None);
    press(&mut flier, &[AfcsKey::YawDamper]);
    assert_eq!(flier.suite.afcs.yaw_status(), YawDamperStatus::Disengaged);
    assert!(last_tone(&flier).is_some());
    flier.fly(5.1);
    assert_eq!(flier.suite.afcs.yaw_status(), YawDamperStatus::Off);
    press(&mut flier, &[AfcsKey::YawDamper, AfcsKey::Disconnect]);
    assert!(!flier.suite.afcs.yaw_damper);
    press(&mut flier, &[AfcsKey::YawDamper]);
    assert_eq!(flier.suite.afcs.yaw_status(), YawDamperStatus::Engaged);
    let before = last_tone(&flier);
    without_servos(&mut flier);
    assert_eq!(flier.suite.afcs.yaw_disconnect, Some(Disconnect::Automatic));
    assert!(last_tone(&flier) > before, "a failed damper is heard too");
}
