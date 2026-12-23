use super::{AfcsKey, Disconnect, Lateral, Vertical};
use crate::command::{Command, NavCommand, RadioCommand, Select, TunerId, VnavCommand};
use crate::demo::{FIELD, FIELD_FT, Flier, LOCALIZER_KHZ, VOR_KHZ, point};
use crate::earth::wrap_180;
use crate::navdata::PointKind;
use crate::suite::alerts::Sound;
use crate::suite::fms::{PlanCommand, PlanEdit};
use crate::suite::nav::{NavSource, SourceKind};
use crate::suite::vnav::VnavProfile;
use alloc::borrow::ToOwned;
use alloc::boxed::Box;

mod states;
mod table;

fn press(flier: &mut Flier, key: AfcsKey) {
    flier.send(Command::Afcs(key));
}

fn modes(flier: &Flier) -> (Lateral, Vertical) {
    (flier.suite.afcs.lateral, flier.suite.afcs.vertical)
}

fn heard(flier: &Flier, sound: Sound) -> bool {
    flier.suite.alerts.sounds.iter().any(|(_, s)| *s == sound)
}

fn load(flier: &mut Flier, key: &str) {
    flier.send(Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: key.to_owned(),
        transition: Some("ALPHA".to_owned()),
        activate: false,
    }));
}

#[test]
fn engages_in_roll_and_pitch_hold() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    press(&mut flier, AfcsKey::Autopilot);
    assert!(flier.suite.afcs.engaged && flier.suite.afcs.director);
    assert_eq!(modes(&flier), (Lateral::Roll, Vertical::Pitch));
    assert_eq!(
        flier.suite.afcs.altitude_armed,
        Some(Vertical::SelectedCapture)
    );
}

#[test]
fn roll_hold_levels_small_banks_and_keeps_larger_ones() {
    for (bank, held) in [(4.0, 0.0), (-12.0, -12.0), (28.0, 20.0)] {
        let mut flier = Flier::at(270.0, 20.0, 90.0);
        flier.roll_deg = bank;
        flier.fly(0.1);
        press(&mut flier, AfcsKey::Autopilot);
        flier.fly(10.0);
        assert!(
            (flier.roll_deg - held).abs() < 0.6,
            "{bank} held {}",
            flier.roll_deg
        );
    }
}

#[test]
fn heading_turns_the_way_the_bug_was_turned() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.send(Command::Select(Select::HeadingToCurrent));
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Heading);
    flier.send(Command::Select(Select::TurnHeading(200)));
    flier.fly(20.0);
    assert!(
        flier.roll_deg > 10.0,
        "turns right though left is shorter: {}",
        flier.roll_deg
    );
    flier.fly(80.0);
    let off = wrap_180(flier.heading() - flier.suite.selections.heading_deg);
    assert!(off.abs() < 1.5, "{off}");
    assert!(flier.roll_deg.abs() < 2.0);
}

#[test]
fn climbs_to_the_selected_altitude_and_holds_it() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    flier.send(Command::Select(Select::Altitude(4_500.0)));
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::VerticalSpeed);
    press(&mut flier, AfcsKey::Wheel(6));
    flier.thrust += 1.3;
    flier.fly(20.0);
    let wanted = flier.suite.afcs.reference.vs_fpm;
    assert!((flier.vs_fpm - wanted).abs() < 60.0, "{}", flier.vs_fpm);
    let captured = flier.fly_until(200.0, |f| {
        f.suite.afcs.vertical == Vertical::SelectedCapture
    });
    assert!(captured);
    assert!(flier.suite.afcs.flashing.vertical_s > 9.0);
    assert!(flier.fly_until(60.0, |f| f.suite.afcs.vertical == Vertical::Altitude));
    let mut highest: f64 = 0.0;
    for _ in 0..60 {
        flier.fly(1.0);
        highest = highest.max(flier.altitude_ft);
    }
    assert!(highest < 4_560.0, "overshot to {highest}");
    let altitude = flier.suite.flight.altitude_ft.unwrap();
    assert!((altitude - 4_500.0).abs() < 25.0, "{altitude}");
}

#[test]
fn altitude_hold_moves_no_further_than_the_wheel_allows() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    press(&mut flier, AfcsKey::Altitude);
    press(&mut flier, AfcsKey::Wheel(50));
    assert!((flier.suite.afcs.reference.altitude_ft - 3_200.0).abs() < 1.0);
    press(&mut flier, AfcsKey::Altitude);
    assert_eq!(flier.suite.afcs.vertical, Vertical::Pitch);
}

#[test]
fn airspeed_hold_descends_at_the_speed() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    flier.send(Command::Select(Select::Altitude(1_000.0)));
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Airspeed);
    let reference = flier.suite.afcs.reference.ias_kt;
    flier.thrust -= 0.8;
    flier.fly(60.0);
    let ias = flier.suite.sensed.air.unwrap().ias_kt;
    assert!((ias - reference).abs() < 3.0, "{ias} for {reference}");
    assert!(flier.vs_fpm < -200.0);
}

#[test]
fn follows_the_plan_in_a_crosswind() {
    let mut flier = Flier::at(275.0, 34.0, 60.0);
    flier.wind = [18.0, 0.0];
    for ident in ["ALPHA", "BRAVO", "KTST"] {
        let at = if ident == "KTST" { 0.0 } else { 270.0 };
        let nm = match ident {
            "ALPHA" => 34.0,
            "BRAVO" => 20.0,
            _ => 0.0,
        };
        let kind = PointKind::Fix;
        flier.send(Command::Plan(PlanCommand::Edit(PlanEdit::Insert(
            usize::MAX,
            Box::new(point(ident, kind, at, nm)),
        ))));
    }
    assert!(flier.suite.fms.leg.is_some());
    flier.fly(0.1);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Nav);
    assert_eq!(flier.suite.afcs.lateral, Lateral::Roll);
    assert_eq!(flier.suite.afcs.lateral_armed, Some(Lateral::Gps));
    press(&mut flier, AfcsKey::Heading);
    flier.send(Command::Select(Select::Heading(130.0)));
    assert!(flier.fly_until(300.0, |f| f.suite.afcs.lateral == Lateral::Gps));
    flier.fly(240.0);
    let across = flier.suite.fms.guidance.unwrap().across_nm;
    assert!(across.abs() < 0.03, "{across}");
}

#[test]
fn flies_an_ils_to_the_runway() {
    let mut flier = Flier::at(278.0, 16.0, 70.0);
    flier.altitude_ft = 2_000.0;
    flier.send(Command::Radio(RadioCommand::Active(
        TunerId::Nav(0),
        LOCALIZER_KHZ,
    )));
    load(&mut flier, "I09");
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    flier.send(Command::Select(Select::Altitude(2_000.0)));
    flier.fly(0.5);
    assert_eq!(flier.suite.nav.cdi.kind, SourceKind::Localizer);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Heading);
    flier.send(Command::Select(Select::Heading(135.0)));
    press(&mut flier, AfcsKey::Altitude);
    press(&mut flier, AfcsKey::Approach);
    assert_eq!(flier.suite.afcs.lateral_armed, Some(Lateral::Localizer));
    assert_eq!(flier.suite.afcs.path_armed, Some(Vertical::Glideslope));
    assert!(
        flier.fly_until(400.0, |f| f.suite.afcs.lateral == Lateral::Localizer),
        "localizer"
    );
    assert!(
        flier.fly_until(600.0, |f| f.suite.afcs.vertical == Vertical::Glideslope),
        "glide slope"
    );
    flier.thrust -= 1.0;
    assert!(flier.fly_until(400.0, |f| f.altitude_ft < FIELD_FT + 300.0));
    let vdi = flier.suite.nav.vdi.unwrap().up.unwrap();
    let cdi = flier.suite.nav.cdi.right.unwrap();
    assert!(vdi.abs() < 0.4, "vertical {vdi}");
    assert!(cdi.abs() < 0.15, "lateral {cdi}");
}

#[test]
fn flies_a_satellite_approach_after_activation() {
    let mut flier = Flier::at(271.0, 35.0, 90.0);
    flier.altitude_ft = 2_000.0;
    load(&mut flier, "R09");
    flier.send(Command::Plan(PlanCommand::ActivateApproach));
    flier.fly(0.5);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Altitude);
    press(&mut flier, AfcsKey::Approach);
    assert_eq!(flier.suite.afcs.path_armed, Some(Vertical::Glidepath));
    assert!(
        flier.fly_until(1_500.0, |f| f.suite.afcs.vertical == Vertical::Glidepath),
        "{:?} {:?}",
        modes(&flier),
        flier.suite.fms.glidepath
    );
    assert_eq!(flier.suite.fms.phase_label(), "LPV");
    flier.thrust -= 1.0;
    assert!(flier.fly_until(400.0, |f| f.altitude_ft < FIELD_FT + 350.0));
    let vdi = flier.suite.nav.vdi.unwrap().up.unwrap();
    assert!(vdi.abs() < 0.4, "vertical {vdi}");
    assert!(flier.fly_until(200.0, |f| f.suite.fms.suspended));
    assert_eq!(flier.suite.fms.phase_label(), "SUSP");
}

#[test]
fn descends_on_the_vertical_profile() {
    let mut flier = Flier::at(270.0, 34.0, 90.0);
    flier.altitude_ft = 5_000.0;
    for (ident, nm) in [("ALPHA", 35.0), ("BRAVO", 5.0), ("KTST", 0.0)] {
        flier.send(Command::Plan(PlanCommand::Edit(PlanEdit::Insert(
            usize::MAX,
            Box::new(point(ident, PointKind::Fix, 270.0, nm)),
        ))));
    }
    flier.send(Command::Vnav(VnavCommand::Set(Some(VnavProfile {
        waypoint: "BRAVO".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 2_000.0,
        above_waypoint: false,
        before_nm: 0.0,
    }))));
    flier.send(Command::Select(Select::Altitude(1_500.0)));
    flier.fly(0.2);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Nav);
    press(&mut flier, AfcsKey::Altitude);
    press(&mut flier, AfcsKey::VerticalNav);
    assert_eq!(flier.suite.afcs.path_armed, Some(Vertical::Profile));
    assert!(flier.fly_until(1_200.0, |f| f.suite.afcs.vertical == Vertical::Profile));
    assert_eq!(
        flier.suite.afcs.altitude_armed,
        Some(Vertical::ProfileCapture)
    );
    flier.thrust -= 0.8;
    flier.fly(60.0);
    let above = flier.suite.vnav.path.unwrap().above_ft.unwrap();
    assert!(above.abs() < 60.0, "{above}");
    assert!(flier.fly_until(600.0, |f| {
        f.suite.afcs.vertical == Vertical::ProfileCapture
    }));
    assert!(flier.fly_until(60.0, |f| f.suite.afcs.vertical == Vertical::Altitude));
    flier.thrust += 0.8;
    flier.fly(20.0);
    assert!(
        (flier.altitude_ft - 2_000.0).abs() < 40.0,
        "{}",
        flier.altitude_ft
    );
}

#[test]
fn a_lost_signal_reverts_to_wings_level() {
    let mut flier = Flier::at(180.0, 25.0, 0.0);
    flier.send(Command::Radio(RadioCommand::Active(
        TunerId::Nav(0),
        VOR_KHZ,
    )));
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    flier.fly(0.1);
    flier.send(Command::Select(Select::CentreCourse));
    flier.fly(0.1);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Nav);
    flier.fly(1.0);
    assert_eq!(flier.suite.afcs.lateral, Lateral::Vor);
    flier.send(Command::Radio(RadioCommand::Active(
        TunerId::Nav(0),
        113_000,
    )));
    assert_eq!(flier.suite.afcs.lateral, Lateral::Roll);
    let lost = flier.suite.afcs.flashing.lost_lateral.unwrap();
    assert_eq!(lost.0, Lateral::Vor);
    flier.fly(11.0);
    assert_eq!(flier.suite.afcs.flashing.lost_lateral, None);
    assert!(flier.roll_deg.abs() < 1.0);
}

#[test]
fn a_manual_disconnect_flashes_and_a_failure_stays() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Disconnect);
    assert!(!flier.suite.afcs.engaged && flier.suite.afcs.director);
    assert!(matches!(
        flier.suite.afcs.disconnect,
        Some(Disconnect::Manual(_))
    ));
    assert!(heard(&flier, Sound::Disconnect));
    flier.fly(6.0);
    assert_eq!(flier.suite.afcs.disconnect, None);
    press(&mut flier, AfcsKey::Autopilot);
    flier.servos.available = false;
    flier.fly(30.0);
    assert_eq!(flier.suite.afcs.disconnect, Some(Disconnect::Automatic));
    press(&mut flier, AfcsKey::Disconnect);
    assert_eq!(flier.suite.afcs.disconnect, None);
}

#[test]
fn level_engages_the_autopilot_and_levels() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.roll_deg = 40.0;
    flier.pitch_deg = 8.0;
    press(&mut flier, AfcsKey::Level);
    flier.fly(20.0);
    assert_eq!(modes(&flier), (Lateral::Level, Vertical::Level));
    assert!(flier.roll_deg.abs() < 1.0);
    assert!(flier.vs_fpm.abs() < 60.0, "{}", flier.vs_fpm);
}

#[test]
fn a_slow_autopilot_lowers_the_nose() {
    let mut flier = Flier::at(270.0, 40.0, 90.0);
    press(&mut flier, AfcsKey::Autopilot);
    press(&mut flier, AfcsKey::Altitude);
    flier.thrust = 0.2;
    assert!(flier.fly_until(120.0, |f| {
        f.suite.afcs.limit == Some(super::SpeedLimit::Minimum)
    }));
    flier.fly(60.0);
    let ias = flier.suite.sensed.air.unwrap().ias_kt;
    assert!(ias > 65.0, "{ias}");
    assert!(flier.vs_fpm < -300.0);
}

#[test]
fn protection_pushes_back_and_then_levels() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.hands = Some([55.0, 3.0]);
    assert!(flier.fly_until(10.0, |f| f.suite.afcs.protection.push().active()));
    let push = flier.suite.afcs.protection.push();
    assert!((push.roll.unwrap().toward_deg - 30.0).abs() < 0.1);
    assert!(!flier.suite.afcs.engaged);
    assert!(flier.fly_until(12.0, |f| f.suite.afcs.engaged));
    assert_eq!(modes(&flier), (Lateral::Level, Vertical::Level));
    assert!(heard(&flier, Sound::EngagingAutopilot));
}

#[test]
fn protection_pushes_harder_the_higher_the_nose_and_lets_go_inside_the_limit() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let mut strength_at = |pitch_deg: f64| {
        flier.hands = Some([0.0, pitch_deg]);
        flier.pitch_deg = pitch_deg;
        flier.tas_kt = 100.0;
        flier.fly(0.1);
        let push = flier.suite.afcs.protection.push().pitch;
        assert!(push.is_none_or(|push| push.toward_deg < pitch_deg));
        push.map(|push| push.strength)
    };
    assert_eq!(strength_at(18.0), None, "nothing below the limit");
    let (first, most) = (strength_at(21.0).unwrap(), strength_at(25.5).unwrap());
    assert!(first < most, "{first} then {most}");
    assert!((most - 1.0).abs() < 1e-9);
    let going = strength_at(17.0).unwrap();
    assert!(going < first, "{going} on the way back");
    assert_eq!(strength_at(14.5), None);
}

#[test]
fn holding_the_disconnect_turns_protection_off() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.hands = Some([55.0, 3.0]);
    flier.servos.disconnect_held = true;
    flier.fly(4.0);
    assert!(flier.suite.afcs.protection.enabled);
    assert!(!flier.suite.afcs.protection.push().active());
    flier.fly(2.0);
    assert!(!flier.suite.afcs.protection.enabled);
    let alerts = &flier.suite.alerts.crew;
    assert!(alerts.iter().any(|alert| alert.text == "ESP OFF"));
}

#[test]
fn protection_is_quiet_near_the_ground() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.altitude_ft = FIELD_FT + 150.0;
    flier.hands = Some([50.0, 3.0]);
    flier.fly(2.0);
    assert!(!flier.suite.afcs.protection.push().active());
    assert!(FIELD.distance_nm(flier.at) < 10.0);
}
