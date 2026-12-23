//! The autopilot's modes and alerts in the status box, on the command bars and in its
//! window.

use sim3x_avionics::Command;
use sim3x_avionics::command::{Select, VnavCommand};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::suite::afcs::{AfcsKey, Lateral, Vertical};

use super::Shot;
use super::flying::{descend, fly, full, inbound, vor};
use crate::unit::act::Popup;

pub(super) const SHOTS: &[Shot] = &[
    ("06-afcs-director-only", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Director], 1.0);
    }),
    ("06-afcs-heading-altitude-hold", |crew| {
        full(crew);
        fly(
            crew,
            &[AfcsKey::Autopilot, AfcsKey::Heading, AfcsKey::Altitude],
            4.0,
        );
    }),
    ("06-afcs-track-vertical-speed", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(5_000.0)));
        fly(
            crew,
            &[
                AfcsKey::Autopilot,
                AfcsKey::Track,
                AfcsKey::VerticalSpeed,
                AfcsKey::Wheel(5),
            ],
            4.0,
        );
    }),
    ("06-afcs-nav-airspeed", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(5_000.0)));
        fly(
            crew,
            &[
                AfcsKey::Autopilot,
                AfcsKey::Nav,
                AfcsKey::Airspeed,
                AfcsKey::YawDamper,
            ],
            4.0,
        );
    }),
    ("06-afcs-altitude-capture", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(3_400.0)));
        fly(
            crew,
            &[
                AfcsKey::Autopilot,
                AfcsKey::Heading,
                AfcsKey::VerticalSpeed,
                AfcsKey::Wheel(6),
            ],
            2.0,
        );
        let captured = |flier: &Flier| flier.altitude_ft > 3_330.0;
        crew.flier.fly_until(120.0, captured);
        crew.pass(1.0);
    }),
    ("06-afcs-approach-armed", |crew| {
        inbound(crew, 9.0, 1_900.0);
        full(crew);
        fly(
            crew,
            &[AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach],
            3.0,
        );
    }),
    ("06-afcs-approach-glideslope", |crew| {
        inbound(crew, 9.0, 1_900.0);
        full(crew);
        fly(
            crew,
            &[AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach],
            170.0,
        );
    }),
    ("06-afcs-go-around", |crew| {
        inbound(crew, 9.0, 1_900.0);
        full(crew);
        fly(
            crew,
            &[AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach],
            170.0,
        );
        fly(crew, &[AfcsKey::TakeoffGoAround], 2.0);
    }),
    ("06-afcs-level", |crew| {
        full(crew);
        crew.flier.hands = Some([25.0, 6.0]);
        crew.pass(3.0);
        fly(crew, &[AfcsKey::Level], 1.0);
    }),
    ("06-afcs-disconnected-by-the-crew", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Heading], 3.0);
        fly(crew, &[AfcsKey::Disconnect], 0.5);
    }),
    ("06-afcs-servos-lost", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Heading], 3.0);
        crew.flier.servos.available = false;
        crew.pass(1.0);
    }),
    ("06-afcs-navigation-lost", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Nav], 30.0);
        crew.flier.gps = false;
        crew.pass(3.0);
    }),
    ("06-afcs-trim-down", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot], 3.0);
        crew.flier.servos.pitch_effort = -0.9;
        crew.pass(15.0);
    }),
    ("06-afcs-maximum-speed", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(500.0)));
        fly(
            crew,
            &[
                AfcsKey::Autopilot,
                AfcsKey::VerticalSpeed,
                AfcsKey::Wheel(-20),
            ],
            1.0,
        );
        crew.flier.tas_kt = 175.0;
        crew.flier.trim_for(178.0);
        crew.pass(3.0);
    }),
    ("06-afcs-minimum-speed", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Altitude], 1.0);
        crew.flier.thrust = 0.0;
        crew.pass(45.0);
    }),
    ("06-afcs-altitude-hold-with-its-reference", |crew| {
        full(crew);
        let keys = [AfcsKey::Autopilot, AfcsKey::Heading, AfcsKey::Altitude];
        fly(crew, &keys, 15.0);
    }),
    ("06-afcs-vertical-speed-after-ten-seconds", |crew| {
        full(crew);
        let keys = [
            AfcsKey::Autopilot,
            AfcsKey::VerticalSpeed,
            AfcsKey::Wheel(4),
        ];
        fly(crew, &keys, 12.0);
    }),
    ("06-afcs-descending-by-vertical-speed", |crew| {
        full(crew);
        let keys = [
            AfcsKey::Autopilot,
            AfcsKey::VerticalSpeed,
            AfcsKey::Wheel(-4),
        ];
        fly(crew, &keys, 2.0);
    }),
    ("06-afcs-altitude-captured-black-on-green", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(3_300.0)));
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::VerticalSpeed], 0.1);
        fly(crew, &[AfcsKey::Wheel(6)], 1.0);
        let held = |flier: &Flier| flier.suite.afcs.vertical == Vertical::Altitude;
        crew.flier.fly_until(120.0, held);
        crew.pass(1.0);
    }),
    ("06-afcs-vor-armed", |crew| {
        vor(crew);
        full(crew);
        crew.flier.send(Command::Select(Select::Course(40.0)));
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Heading], 1.0);
        fly(crew, &[AfcsKey::Nav], 2.0);
    }),
    ("06-afcs-vor-lost", |crew| {
        vor(crew);
        full(crew);
        crew.flier.send(Command::Select(Select::CentreCourse));
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Nav], 2.0);
        let flown = |flier: &Flier| flier.suite.afcs.lateral == Lateral::Vor;
        crew.flier.fly_until(600.0, flown);
        crew.pass(12.0);
        crew.flier.fault = |sensed| sensed.nav = [None, None];
        crew.pass(2.0);
    }),
    ("06-afcs-preflight-test", |crew| {
        full(crew);
        crew.flier.uptime_s = 0.0;
        crew.flier.suite.afcs = Default::default();
        crew.pass(1.0);
    }),
    ("06-afcs-no-attitude", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot], 2.0);
        crew.flier.fault = |sensed| sensed.attitude = None;
        crew.pass(1.0);
    }),
    ("06-afcs-director-without-autopilot", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Director], 2.0);
        crew.flier.servos.available = false;
        crew.pass(3.0);
    }),
    ("06-afcs-window-altitude-hold", |crew| {
        fly(crew, &[AfcsKey::Autopilot, AfcsKey::Altitude], 2.0);
        crew.open(Popup::ModeController);
    }),
    ("06-afcs-window-off", |crew| {
        crew.open(Popup::ModeController)
    }),
    ("06-afcs-attitude-lost-and-acknowledged", |crew| {
        full(crew);
        fly(crew, &[AfcsKey::Autopilot], 2.0);
        crew.flier.fault = |sensed| sensed.attitude = None;
        crew.pass(1.0);
        fly(crew, &[AfcsKey::Acknowledge], 1.0);
    }),
    ("06-afcs-descent-lost", |crew| {
        descend(crew, 0.0);
        full(crew);
        let keys = [
            AfcsKey::Autopilot,
            AfcsKey::Nav,
            AfcsKey::Altitude,
            AfcsKey::VerticalNav,
        ];
        crew.flier.send(Command::Select(Select::Altitude(1_200.0)));
        fly(crew, &keys, 1.0);
        let met = |flier: &Flier| flier.suite.afcs.vertical == Vertical::Profile;
        crew.flier.fly_until(600.0, met);
        crew.pass(12.0);
        crew.flier.send(Command::Vnav(VnavCommand::Set(None)));
        crew.pass(2.0);
    }),
];
