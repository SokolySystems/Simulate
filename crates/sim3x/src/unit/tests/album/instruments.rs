//! The flight instruments at their rarer sides: the view outside, what failed or is not
//! ready, and what the pilot is warned of.

use sim3x_avionics::Command;
use sim3x_avionics::command::{NavCommand, RadioCommand, Select, Setting, TunerId, VnavCommand};
use sim3x_avionics::demo::{FIELD, Flier, LOCALIZER_KHZ, VOR_KHZ, World};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, Obstacle};
use sim3x_avionics::sensed::{Attitude, Sensed, Standby, Traffic};
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::fms::{PlanCommand, PlanSource};
use sim3x_avionics::suite::nav::NavSource;
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::crew::Crew;
use super::Shot;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, Pad, Popup};
use crate::unit::planning::Worked;

/// On the approach `key` over the country, `nm` out and `off_nm` left of its middle.
pub(in crate::unit::tests) fn approaching(key: &str, nm: f64, off_nm: f64, high: f64) -> Crew {
    let mut crew = Crew::aboard();
    let mut flier = Flier::at(270.0, nm, 90.0);
    flier.world = World::country();
    flier.at = FIELD.moved(270.0, nm).moved(0.0, off_nm);
    flier.altitude_ft = high;
    flier.send(Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: key.to_owned(),
        transition: None,
        activate: false,
    }));
    let points = &flier.suite.fms.plan.points;
    let next = points
        .iter()
        .position(|p| p.point.at.distance_nm(FIELD) < nm);
    flier.send(Command::Plan(PlanCommand::ActivateLeg(next.unwrap())));
    flier.send(Command::Select(Select::Altitude(2_000.0)));
    crew.flier = flier;
    crew.hold(Key::Back);
    crew.pass(0.5);
    crew
}

fn attitude(sensed: &mut Sensed, change: impl FnOnce(&mut Attitude)) {
    if let Some(attitude) = &mut sensed.attitude {
        change(attitude);
    }
}

fn full_with(crew: &mut Crew, fault: fn(&mut Sensed)) {
    crew.hold(Key::Back);
    crew.flier.fault = fault;
    crew.pass(1.0);
}

/// The engine is short of everything and the standby instrument stands in for both units.
pub(in crate::unit::tests) fn much_fails(sensed: &mut Sensed) {
    let engine = &mut sensed.engine;
    engine.oil_psi = Some(12.0);
    engine.volts = Some(23.0);
    engine.oil_f = Some(249.0);
    engine.fuel_left_gal = Some(2.0);
    engine.fuel_right_gal = Some(2.0);
    sensed.standby = Some(Standby {
        air: sensed.air.take(),
        attitude: sensed.attitude.take(),
    });
}

/// Five aircraft: a threat ahead, one near, one far, one beside and one of unknown height.
pub(in crate::unit::tests) fn busy_sky(sensed: &mut Sensed) {
    let Some(fix) = sensed.gps else { return };
    let track = |id: u32, right: f64, nm: f64, above: Option<f64>, toward: Option<f64>| Traffic {
        ident: format!("T{id}"),
        at: fix.at.moved(fix.track_deg + right, nm),
        altitude_ft: above.map(|ft| fix.altitude_ft + ft),
        track_deg: toward.map(|deg| fix.track_deg + deg),
        ground_speed_kt: toward.map_or(0.0, |_| 110.0),
        ..Traffic::default()
    };
    sensed.traffic = Some(vec![
        track(1, 4.0, 0.8, Some(100.0), Some(180.0)),
        track(2, -4.0, 3.5, Some(300.0), Some(0.0)),
        track(3, -11.0, 6.0, Some(1_900.0), Some(20.0)),
        track(4, 3.0, 2.0, None, Some(0.0)),
        track(5, 0.0, 0.02, Some(5.0), Some(0.0)),
    ]);
}

fn mast(at: LatLon, ground_ft: f64, height_ft: f64) -> Obstacle {
    Obstacle {
        at,
        top_msl_ft: ground_ft + height_ft,
        height_ft,
        lighted: height_ft > 500.0,
    }
}

/// Low over the plain toward three masts, `ahead_nm` before the nearest.
pub(in crate::unit::tests) fn masts(ahead_nm: f64) -> Crew {
    let mut crew = Crew::aboard();
    let mut flier = Flier::at(200.0, 8.0, 90.0);
    let here = flier.at;
    flier.world.obstacles = [
        (ahead_nm, 90.0, 900.0),
        (3.2, 78.0, 450.0),
        (4.5, 99.0, 1_200.0),
    ]
    .map(|(nm, course, high)| mast(here.moved(course, nm), 50.0, high))
    .to_vec();
    flier.altitude_ft = 750.0;
    crew.flier = flier;
    crew.hold(Key::Back);
    crew.pass(1.5);
    crew
}

/// Low toward ground that stands `ridge_ft` high.
pub(in crate::unit::tests) fn ridge(ridge_ft: f64, heading: f64) -> Crew {
    let mut crew = Crew::aboard();
    let mut flier = Flier::at(90.0, 8.6, heading);
    flier.world.ridge_ft = ridge_ft;
    flier.altitude_ft = 900.0;
    crew.flier = flier;
    crew.hold(Key::Back);
    crew.pass(1.5);
    crew
}

pub(super) const SHOTS: &[Shot] = &[
    ("01-pfd-slip", |crew| {
        crew.hold(Key::Back);
        crew.flier.fault = |sensed| {
            if let Some(attitude) = &mut sensed.attitude {
                attitude.lateral_g = 0.12;
            }
        };
        crew.pass(3.0);
    }),
    ("02-altitude-nearing-the-bug", |crew| {
        crew.hold(Key::Back);
        crew.flier.send(Command::Select(Select::Altitude(3_600.0)));
        crew.flier.hands = Some([0.0, 5.0]);
        crew.pass(3.0);
    }),
    ("02-altitude-left", |crew| {
        crew.hold(Key::Back);
        crew.flier.send(Command::Select(Select::Altitude(3_000.0)));
        crew.pass(6.0);
        crew.flier.hands = Some([0.0, 8.0]);
        crew.pass(22.0);
    }),
    ("02-minimums-near", |crew| {
        crew.hold(Key::Back);
        crew.flier
            .send(Command::Select(Select::Minimums(Some(2_900.0))));
        crew.flier.hands = Some([0.0, -2.0]);
        crew.pass(3.0);
    }),
    ("02-minimums-reached", |crew| {
        crew.hold(Key::Back);
        crew.flier
            .send(Command::Select(Select::Minimums(Some(2_990.0))));
        crew.flier.hands = Some([0.0, -2.0]);
        crew.pass(8.0);
    }),
    ("11-view-sign-without-name", |crew| {
        *crew = approaching("R09", 11.0, 0.0, 2_000.0);
    }),
    ("11-view-sign-with-name", |crew| {
        *crew = approaching("R09", 7.4, 0.0, 2_000.0);
    }),
    ("11-view-runway-of-the-approach", |crew| {
        *crew = approaching("R09", 3.6, 0.0, 1_090.0);
    }),
    ("11-view-runway-close-in", |crew| {
        *crew = approaching("R09", 1.5, 0.0, 420.0);
    }),
    ("11-view-gates-off-the-leg", |crew| {
        *crew = approaching("R09", 11.5, 0.45, 2_100.0);
    }),
    ("11-view-gates-of-the-localizer", |crew| {
        *crew = approaching("I09", 9.0, 0.0, 1_900.0);
        let nav = TunerId::Nav(0);
        let tune = sim3x_avionics::command::RadioCommand::Active(nav, LOCALIZER_KHZ);
        crew.flier.send(Command::Radio(tune));
        let source = NavCommand::Source(NavSource::Vloc(0));
        crew.flier.send(Command::Nav(source));
        crew.pass(0.5);
    }),
    ("11-view-masts", |crew| *crew = masts(2.6)),
    ("11-view-mast-ahead", |crew| *crew = masts(0.9)),
    ("11-view-ridge-ahead", |crew| *crew = ridge(1_100.0, 90.0)),
    ("11-view-traffic", |crew| {
        full_with(crew, busy_sky);
        crew.pass(6.0);
    }),
    ("11-view-traffic-behind", |crew| {
        full_with(crew, |sensed| {
            let Some(fix) = sensed.gps else { return };
            sensed.traffic = Some(vec![Traffic {
                at: fix.at.moved(fix.track_deg - 120.0, 0.3),
                altitude_ft: Some(fix.altitude_ft + 100.0),
                track_deg: Some(fix.track_deg),
                ground_speed_kt: 110.0,
                ..Traffic::default()
            }]);
        });
        crew.pass(6.0);
    }),
    ("12-aligning-on-the-ground", |crew| {
        full_with(crew, |sensed| {
            sensed.on_ground = true;
            (sensed.attitude, sensed.aligning) = (None, Some(0.3));
        });
    }),
    ("12-aligning-in-flight", |crew| {
        full_with(crew, |sensed| {
            (sensed.attitude, sensed.aligning) = (None, Some(0.6));
        });
    }),
    ("12-aligning-again", |crew| {
        full_with(crew, |sensed| sensed.aligning = Some(0.6));
    }),
    ("12-heading-doubtful", |crew| {
        full_with(crew, |sensed| {
            attitude(sensed, |attitude| attitude.heading_doubtful = true);
        });
    }),
    ("12-comparison-with-the-standby", |crew| {
        full_with(crew, |sensed| {
            let mut other = sensed.attitude;
            if let Some(other) = &mut other {
                other.pitch_deg += 9.0;
                other.heading_deg = None;
            }
            sensed.standby = Some(Standby {
                air: None,
                attitude: other,
            });
        });
        crew.pass(8.0);
    }),
    ("12-more-crew-alerts-than-lines", |crew| {
        full_with(crew, much_fails);
        crew.pass(3.0);
    }),
    ("04-round-gauges-holding-airspeed", |crew| {
        round_gauges_holding(crew, AfcsKey::Airspeed);
    }),
    ("04-round-gauges-holding-vertical-speed", |crew| {
        round_gauges_holding(crew, AfcsKey::VerticalSpeed);
    }),
    ("06-afcs-climbing-in-the-split-view", |crew| {
        crew.flier.send(Command::Select(Select::Altitude(9_000.0)));
        for key in [
            AfcsKey::Autopilot,
            AfcsKey::VerticalSpeed,
            AfcsKey::Wheel(10),
        ] {
            crew.flier.send(Command::Afcs(key));
        }
        crew.pass(12.0);
    }),
    ("12-pitch-trim-failed", |crew| {
        crew.hold(Key::Back);
        crew.flier.send(Command::Afcs(AfcsKey::Autopilot));
        crew.flier.servos.trim_failed = true;
        crew.flier.servos.pitch_effort = -0.9;
        crew.pass(1.0);
    }),
    ("13-incidence-on-approach", |crew| {
        full_with(crew, |sensed| incidence(sensed, 0.6));
    }),
    ("13-incidence-caution", |crew| {
        full_with(crew, |sensed| incidence(sensed, 0.78));
    }),
    ("13-incidence-stall", |crew| {
        full_with(crew, |sensed| incidence(sensed, 0.95));
    }),
    ("13-protection-in-roll", |crew| hands(crew, [52.0, 3.0])),
    ("13-protection-nose-low", |crew| hands(crew, [0.0, -19.0])),
    ("13-protection-nose-high", |crew| hands(crew, [0.0, 26.0])),
    ("14-obs-asked", |crew| {
        crew.hold(Key::Back);
        crew.tap_on(|act| matches!(act, crate::unit::act::Act::Open(Popup::Confirm { .. })));
    }),
    ("14-obs-keypad", |crew| {
        let obs = PlanCommand::Obs(Some(75.0));
        crew.flier.send(Command::Plan(obs));
        crew.pass(0.5);
        crew.open(Popup::Pad(Pad::new(
            Entry::Obs,
            &crew.flier.suite,
            Worked::Active,
        )));
    }),
    ("14-course-keypad", |crew| {
        let tune = RadioCommand::Active(TunerId::Nav(0), VOR_KHZ);
        crew.flier.send(Command::Radio(tune));
        let source = NavCommand::Source(NavSource::Vloc(0));
        crew.flier.send(Command::Nav(source));
        crew.pass(1.0);
        crew.tap(&Act::Enter(Entry::Course));
    }),
    ("14-hsi-internal-source", |crew| {
        crew.hold(Key::Back);
        let internal = PlanCommand::Source(PlanSource::Internal);
        crew.flier.send(Command::Plan(internal));
        crew.pass(1.0);
    }),
    ("14-hsi-leg-without-position", |crew| {
        crew.hold(Key::Back);
        crew.flier.gps = false;
        crew.pass(3.0);
    }),
    ("14-no-glidepath", |crew| {
        *crew = approaching("R09", 5.0, 0.0, 1_500.0);
        crew.flier.fault = |sensed| {
            if let Some(fix) = &mut sensed.gps {
                fix.augmented = false;
            }
        };
        crew.pass(1.0);
    }),
    ("14-no-glide-slope", |crew| {
        *crew = approaching("I09", 9.0, 0.0, 1_900.0);
        crew.flier.fault = |sensed| {
            for signal in sensed.nav.iter_mut().flatten() {
                use sim3x_avionics::sensed::NavGuidance;
                if let NavGuidance::Localizer { up_deg, .. } = &mut signal.guidance {
                    *up_deg = None;
                }
            }
        };
        let source = NavCommand::Source(NavSource::Vloc(0));
        crew.flier.send(Command::Nav(source));
        crew.pass(1.0);
    }),
    ("14-descent-on-a-direct-to", |crew| {
        crew.flier = Flier::at(270.0, 24.0, 90.0);
        crew.flier.altitude_ft = 5_500.0;
        crew.pass(0.3);
        let field = crew.flier.world.named("KTST", crew.flier.at).remove(0);
        let direct = PlanCommand::DirectTo(Box::new(field), None);
        crew.flier.send(Command::Plan(direct));
        crew.hold(Key::Back);
        crew.open(Popup::Vnav);
        crew.tap_on(|act| matches!(act, Act::Send(Command::Vnav(VnavCommand::Set(Some(_))))));
        crew.pass(0.5);
    }),
    ("14-descent-beside-a-glide-slope", |crew| {
        *crew = approaching("I09", 8.5, 0.0, 2_300.0);
        let profile = VnavProfile {
            waypoint: "KTST".to_owned(),
            rate_fpm: 500.0,
            altitude_ft: 800.0,
            above_waypoint: true,
            before_nm: 2.0,
        };
        let points = &crew.flier.suite.fms.plan.points;
        let to = points.iter().rfind(|p| p.point.ident == "RW09");
        let profile = VnavProfile {
            waypoint: to.map_or(profile.waypoint, |p| p.point.ident.clone()),
            above_waypoint: false,
            ..profile
        };
        crew.flier
            .send(Command::Vnav(VnavCommand::Set(Some(profile))));
        crew.pass(2.0);
    }),
];

fn round_gauges_holding(crew: &mut Crew, key: AfcsKey) {
    crew.hold(Key::Back);
    let mut setup = crew.flier.suite.settings.pfd;
    setup.round_gauges = true;
    crew.flier.send(Command::Set(Setting::Pfd(setup)));
    crew.flier.send(Command::Select(Select::Altitude(5_000.0)));
    for key in [AfcsKey::Autopilot, key, AfcsKey::Wheel(3)] {
        crew.flier.send(Command::Afcs(key));
    }
    crew.pass(3.0);
}

fn incidence(sensed: &mut Sensed, aoa: f64) {
    if let Some(air) = &mut sensed.air {
        air.aoa = Some(aoa);
    }
}

/// The hands put the aircraft in an attitude, high enough for the servos to push back.
fn hands(crew: &mut Crew, [roll_deg, pitch_deg]: [f64; 2]) {
    crew.hold(Key::Back);
    crew.flier.altitude_ft = 6_000.0;
    crew.flier.hands = Some([roll_deg, pitch_deg]);
    crew.flier.roll_deg = roll_deg;
    crew.flier.pitch_deg = pitch_deg;
    crew.pass(0.6);
}
