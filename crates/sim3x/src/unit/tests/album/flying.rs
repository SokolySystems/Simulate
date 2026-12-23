//! The flight instruments, the annunciations and the flags.

use sim_glass::Knob;
use sim3x_avionics::Command;
use sim3x_avionics::command::TunerId;
use sim3x_avionics::command::{
    AlertCommand, NavCommand, RadioCommand, Select, Setting, VnavCommand,
};
use sim3x_avionics::demo::{FIELD, Flier, LOCALIZER_KHZ, VOR_KHZ};
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::nav::{BearingSource, NavSource};
use sim3x_avionics::suite::radios::TransponderMode;
use sim3x_avionics::suite::settings::{GMeterView, Inset, Units, WindView};
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::crew::Crew;
use super::{Shot, set_pfd};
use crate::unit::Key;
use crate::unit::act::Popup;

fn full(crew: &mut Crew) {
    crew.hold(Key::Back);
}

fn fly(crew: &mut Crew, keys: &[AfcsKey], seconds: f64) {
    for key in keys {
        crew.flier.send(Command::Afcs(*key));
    }
    crew.pass(seconds);
}

/// On the way to the runway with the localizer tuned and shown.
fn inbound(crew: &mut Crew, nm: f64, altitude_ft: f64) {
    let mut flier = Flier::touring();
    flier.at = FIELD.moved(270.0, nm);
    flier.heading_true = 90.0;
    flier.altitude_ft = altitude_ft;
    flier.wind = [0.0; 2];
    let nav = TunerId::Nav(0);
    flier.send(Command::Radio(RadioCommand::Active(nav, LOCALIZER_KHZ)));
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    flier.send(Command::Select(Select::Course(101.0)));
    flier.send(Command::Select(Select::Heading(101.0)));
    crew.flier = flier;
    crew.pass(1.0);
}

fn vor(crew: &mut Crew) {
    let nav = TunerId::Nav(0);
    crew.flier
        .send(Command::Radio(RadioCommand::Active(nav, VOR_KHZ)));
    crew.flier
        .send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    crew.pass(1.0);
}

fn wind(crew: &mut Crew, view: WindView) {
    set_pfd(crew, |pfd| pfd.wind = view);
    crew.pass(1.0);
}

/// The hands put the aircraft in an attitude, and leave it there.
fn attitude(crew: &mut Crew, roll_deg: f64, pitch_deg: f64) {
    full(crew);
    crew.flier.hands = Some([roll_deg, pitch_deg]);
    crew.flier.roll_deg = roll_deg;
    crew.flier.pitch_deg = pitch_deg;
    crew.pass(0.3);
}

pub(super) const SHOTS: &[Shot] = &[
    ("01-pfd-split", |crew| crew.pass(1.0)),
    ("01-pfd-full", full),
    ("01-pfd-turn-right-20", |crew| attitude(crew, 20.0, 2.0)),
    ("01-pfd-turn-left-45", |crew| attitude(crew, -45.0, 0.0)),
    ("01-pfd-bank-70", |crew| attitude(crew, 70.0, 0.0)),
    ("01-pfd-pitch-up-35", |crew| attitude(crew, 0.0, 35.0)),
    ("01-pfd-pitch-up-55", |crew| attitude(crew, 5.0, 55.0)),
    ("01-pfd-pitch-down-25", |crew| attitude(crew, 0.0, -25.0)),
    ("01-pfd-slip", |crew| {
        full(crew);
        crew.flier.fault = |sensed| {
            if let Some(attitude) = &mut sensed.attitude {
                attitude.lateral_g = 0.12;
            }
        };
        crew.pass(3.0);
    }),
    ("02-speed-never-exceed", |crew| {
        full(crew);
        crew.flier.tas_kt = 176.0;
        crew.flier.trim_for(176.0);
        crew.pass(0.5);
    }),
    ("02-speed-low", |crew| {
        full(crew);
        crew.flier.tas_kt = 46.0;
        crew.flier.trim_for(46.0);
        crew.flier.hands = Some([0.0, 12.0]);
        crew.pass(0.5);
    }),
    ("02-altitude-nearing-the-bug", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(3_600.0)));
        crew.flier.hands = Some([0.0, 5.0]);
        crew.pass(3.0);
    }),
    ("02-altitude-left", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Altitude(3_000.0)));
        crew.pass(6.0);
        crew.flier.hands = Some([0.0, 8.0]);
        crew.pass(22.0);
    }),
    ("02-baro-standard", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Baro(29.92)));
        crew.pass(1.0);
    }),
    ("02-baro-30.42-hectopascals", |crew| {
        full(crew);
        crew.flier.send(Command::Select(Select::Baro(30.42)));
        let units = Units {
            hectopascals: true,
            ..Units::default()
        };
        crew.flier.send(Command::Set(Setting::Units(units)));
        crew.pass(1.0);
    }),
    ("02-minimums-near", |crew| {
        full(crew);
        crew.flier
            .send(Command::Select(Select::Minimums(Some(2_950.0))));
        crew.pass(1.0);
    }),
    ("02-minimums-reached", |crew| {
        full(crew);
        crew.flier
            .send(Command::Select(Select::Minimums(Some(2_990.0))));
        crew.flier.hands = Some([0.0, -2.0]);
        crew.pass(8.0);
    }),
    ("03-hsi-gps", |crew| {
        full(crew);
        crew.pass(2.0);
    }),
    ("03-hsi-vor", |crew| {
        full(crew);
        vor(crew);
    }),
    ("03-hsi-localizer-glideslope", |crew| {
        inbound(crew, 6.0, 1_900.0);
        full(crew);
    }),
    ("03-hsi-no-signal", |crew| {
        full(crew);
        crew.flier
            .send(Command::Nav(NavCommand::Source(NavSource::Vloc(1))));
        crew.pass(1.0);
    }),
    ("03-hsi-bearing-pointers", |crew| {
        full(crew);
        for (pointer, source) in [(0, BearingSource::Gps), (1, BearingSource::NearestAirport)] {
            let bearing = NavCommand::Bearing(pointer, source);
            crew.flier.send(Command::Nav(bearing));
        }
        crew.pass(1.0);
    }),
    ("03-hsi-obs", |crew| {
        full(crew);
        crew.flier.send(Command::Plan(PlanCommand::Obs(Some(75.0))));
        crew.pass(1.0);
    }),
    ("03-hsi-turning", |crew| {
        full(crew);
        crew.flier.hands = Some([15.0, 3.0]);
        crew.pass(6.0);
    }),
    ("03-hsi-knob-on-course-and-baro", |crew| {
        full(crew);
        crew.press(Knob::Left);
    }),
    ("04-wind-off", |crew| wind(crew, WindView::Off)),
    ("04-wind-components", |crew| {
        wind(crew, WindView::Components)
    }),
    ("04-g-meter", |crew| {
        full(crew);
        set_pfd(crew, |pfd| pfd.g_meter = GMeterView::On);
        crew.pass(1.0);
    }),
    ("04-g-meter-by-itself", |crew| {
        full(crew);
        crew.flier.fault = |sensed| {
            if let Some(attitude) = &mut sensed.attitude {
                attitude.normal_g = 2.8;
            }
        };
        crew.pass(1.0);
    }),
    ("04-insets-map-and-traffic", |crew| {
        full(crew);
        set_pfd(crew, |pfd| pfd.insets = [Inset::Map, Inset::Traffic]);
        crew.pass(1.0);
    }),
    ("04-insets-plan-and-nearest", |crew| {
        full(crew);
        set_pfd(crew, |pfd| {
            pfd.insets = [Inset::FlightPlan, Inset::NearestAirports];
        });
        crew.pass(1.0);
    }),
    ("04-round-gauges", |crew| {
        full(crew);
        set_pfd(crew, |pfd| {
            pfd.round_gauges = true;
            pfd.round_attitude = true;
        });
        crew.pass(1.0);
    }),
    ("04-sky-pointer-dual-cue-no-terrain", |crew| {
        full(crew);
        set_pfd(crew, |pfd| {
            pfd.sky_pointer = true;
            pfd.dual_cue = true;
            pfd.synthetic_vision = false;
        });
        fly(crew, &[AfcsKey::Director], 1.0);
    }),
    ("05-vnav-before-descent", |crew| {
        full(crew);
        descend(crew, 6.5);
    }),
    ("05-vnav-on-path", |crew| {
        full(crew);
        descend(crew, 6.5);
        fly(
            crew,
            &[AfcsKey::Autopilot, AfcsKey::Nav, AfcsKey::VerticalNav],
            1.0,
        );
        crew.flier.send(Command::Select(Select::Altitude(1_200.0)));
        crew.pass(230.0);
    }),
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
    ("07-failed-attitude", |crew| {
        full(crew);
        crew.flier.fault = |sensed| sensed.attitude = None;
        crew.pass(2.0);
    }),
    ("07-failed-heading", |crew| {
        full(crew);
        crew.flier.fault = |sensed| {
            if let Some(attitude) = &mut sensed.attitude {
                attitude.heading_deg = None;
            }
        };
        crew.pass(2.0);
    }),
    ("07-failed-air-data", |crew| {
        full(crew);
        crew.flier.fault = |sensed| sensed.air = None;
        crew.pass(2.0);
    }),
    ("07-failed-satellites", |crew| {
        full(crew);
        crew.flier.gps = false;
        crew.pass(8.0);
    }),
    ("07-failed-satellites-split", |crew| {
        crew.flier.gps = false;
        crew.pass(8.0);
    }),
    ("07-failed-everything", |crew| {
        crew.flier.gps = false;
        crew.flier.fault = |sensed| {
            sensed.air = None;
            sensed.attitude = None;
            sensed.engine = Default::default();
            sensed.nav = [None, None];
            sensed.traffic = None;
            sensed.weather = None;
        };
        crew.pass(8.0);
    }),
    ("07-standby-instrument-in-use", |crew| {
        full(crew);
        crew.flier.fault = |sensed| {
            sensed.standby = Some(sim3x_avionics::sensed::Standby {
                air: sensed.air.take(),
                attitude: sensed.attitude.take(),
            });
        };
        crew.pass(2.0);
    }),
    ("08-marker-outer", |crew| marker(crew, 0)),
    ("08-marker-middle", |crew| marker(crew, 1)),
    ("08-marker-inner", |crew| marker(crew, 2)),
    ("08-terrain-caution", |crew| {
        crew.flier.altitude_ft = 700.0;
        crew.flier.hands = Some([0.0, -3.0]);
        crew.pass(6.0);
    }),
    ("08-descent-rate", |crew| {
        full(crew);
        crew.flier.altitude_ft = 1_500.0;
        crew.flier.hands = Some([0.0, -16.0]);
        crew.pass(6.0);
    }),
    ("08-crew-alerts-new", |crew| {
        crew.flier.fault = sick_engine;
        crew.pass(3.0);
    }),
    ("08-crew-alerts-acknowledged", |crew| {
        crew.flier.fault = sick_engine;
        crew.pass(3.0);
        crew.flier.send(Command::Alert(AlertCommand::Acknowledge));
        crew.pass(1.0);
    }),
    ("09-transponder-standby", |crew| {
        crew.flier.send(Command::Radio(RadioCommand::Transponder(
            TransponderMode::Standby,
        )));
        crew.pass(0.5);
    }),
    ("09-transponder-ident-1200", |crew| {
        crew.flier.send(Command::Radio(RadioCommand::Code(4_321)));
        crew.flier.send(Command::Radio(RadioCommand::Ident));
        crew.pass(0.5);
    }),
    ("09-on-the-ground", |crew| {
        crew.flier.fault = |sensed| {
            sensed.on_ground = true;
            if let Some(air) = &mut sensed.air {
                air.ias_kt = 0.0;
                air.vs_fpm = 0.0;
            }
            if let Some(gps) = &mut sensed.gps {
                gps.ground_speed_kt = 0.0;
            }
        };
        crew.pass(3.0);
    }),
    ("09-radio-transmitting-and-receiving", |crew| {
        crew.flier.fault = |sensed| {
            sensed.com_transmitting = [true, false];
            sensed.com_receiving = [false, true];
        };
        crew.pass(0.5);
    }),
    ("10-lean-assist-begun", |crew| {
        crew.flier
            .send(Command::Engine(EngineCommand::LeanAssist(true)));
        crew.pass(2.0);
        crew.open(Popup::LeanAssist);
    }),
];

fn marker(crew: &mut Crew, which: u8) {
    full(crew);
    crew.flier.fault = match which {
        0 => |sensed| sensed.marker = Some(0),
        1 => |sensed| sensed.marker = Some(1),
        _ => |sensed| sensed.marker = Some(2),
    };
    crew.pass(0.5);
}

fn sick_engine(sensed: &mut sim3x_avionics::sensed::Sensed) {
    sensed.engine.oil_psi = Some(12.0);
    sensed.engine.volts = Some(23.0);
    sensed.engine.oil_f = Some(249.0);
    sensed.engine.fuel_left_gal = Some(3.0);
}

fn descend(crew: &mut Crew, before_nm: f64) {
    let points = &crew.flier.suite.fms.plan.points;
    let last = points.last().map(|planned| planned.point.ident.clone());
    let profile = VnavProfile {
        waypoint: last.unwrap(),
        rate_fpm: 500.0,
        altitude_ft: 1_200.0,
        above_waypoint: false,
        before_nm,
    };
    crew.flier
        .send(Command::Vnav(VnavCommand::Set(Some(profile))));
    crew.pass(2.0);
}
