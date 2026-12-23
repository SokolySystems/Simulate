//! What the flight instruments are given: attitude, courses, paths and minimums.

use super::*;
use crate::command::VnavCommand;
use crate::demo::LOCALIZER_KHZ;
use crate::refusal::Refusal;
use crate::suite::afcs::{AfcsKey, Vertical};
use crate::suite::fms::{CdiScale, FlightPhase, PlanEdit};
use crate::suite::nav::{Vdi, VerticalKind};
use crate::suite::vnav::VnavProfile;
use alloc::boxed::Box;

type Fault = fn(&mut Sensed);

fn insert(flier: &mut Flier, ident: &str, nm: f64) {
    let point = Box::new(point(ident, PointKind::Fix, 270.0, nm));
    flier.send(Command::Plan(PlanCommand::Edit(PlanEdit::Insert(
        usize::MAX,
        point,
    ))));
}

/// On the approach `key`, `nm` before the airport on its way to the fix after that place.
fn on_approach(key: &str, nm: f64) -> Flier {
    let mut flier = Flier::at(270.0, nm, 90.0);
    flier.altitude_ft = 2_000.0;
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
    flier.fly(0.2);
    flier
}

#[test]
fn a_reference_that_first_finds_its_level_has_not_failed() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    flier.fault = |sensed| (sensed.attitude, sensed.aligning) = (None, Some(0.4));
    flier.fly(0.1);
    let told = |flier: &Flier, text: &str| {
        let mut crew = flier.suite.alerts.crew.iter();
        crew.any(|alert| alert.text == text)
    };
    assert!(!told(&flier, "AHRS FAIL"));
    assert_eq!(flier.suite.sensed.attitude, None);
    let refused = flier.ask(Command::Afcs(AfcsKey::Autopilot));
    assert!(refused.is_err() && !flier.suite.afcs.engaged);
    // One that aligns again in flight goes on giving an attitude, to be checked.
    flier.fault = |sensed| sensed.aligning = Some(0.4);
    flier.fly(0.1);
    assert!(flier.suite.sensed.attitude.is_some() && !told(&flier, "AHRS FAIL"));
    flier.fault = |sensed| sensed.attitude = None;
    flier.fly(0.1);
    assert!(told(&flier, "AHRS FAIL"));
}

#[test]
fn the_attitude_needs_satellites_or_both_other_aids() {
    let lost: [(Fault, bool); 5] = [
        (|s| s.gps = None, true),
        (|s| s.air = None, true),
        (|s| s.attitude.as_mut().unwrap().heading_deg = None, true),
        (|s| (s.gps, s.air) = (None, None), false),
        (
            |s| {
                s.gps = None;
                s.attitude.as_mut().unwrap().heading_deg = None;
            },
            false,
        ),
    ];
    for (index, (fault, holds)) in lost.into_iter().enumerate() {
        let mut flier = Flier::at(270.0, 20.0, 90.0);
        flier.fault = fault;
        flier.fly(0.1);
        let attitude = flier.suite.sensed.attitude;
        assert_eq!(attitude.is_some(), holds, "{index}");
        let lacking = flier.suite.status.lacking.len();
        assert_eq!(lacking, if holds { 1 } else { 2 }, "{index}");
    }
}

#[test]
fn a_plan_without_position_has_no_course() {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    let field = Box::new(point("KTST", PointKind::Airport, 0.0, 0.0));
    flier.send(Command::Plan(PlanCommand::DirectTo(field, None)));
    flier.fly(0.1);
    let course = flier.suite.nav.cdi.course().unwrap();
    assert!((course - 101.0).abs() < 1.0, "{course}");
    flier.gps = false;
    flier.fly(0.1);
    assert_eq!(flier.suite.nav.cdi.course(), None);
    let nav = Command::Nav(NavCommand::Source(NavSource::Vloc(0)));
    flier.send(nav);
    flier.fly(0.1);
    assert!(flier.suite.nav.cdi.course().is_some());
}

#[test]
fn a_course_of_the_plan_is_changed_only_while_one_is_held() {
    let mut flier = on_approach("R09", 11.0);
    let course = Command::Select(Select::Course(60.0));
    assert_eq!(flier.ask(course.clone()), Err(Refusal::NoReference));
    assert_eq!(flier.suite.fms.obs_deg, None);
    flier.send(Command::Plan(PlanCommand::Obs(Some(101.0))));
    assert_eq!(flier.ask(course), Ok(()));
    assert_eq!(flier.suite.fms.obs_deg, Some(60.0));
}

#[test]
fn the_height_of_the_final_path_is_that_of_no_deviation() {
    // Before the final approach fix the path is shown ahead of time, past it it guides.
    for (nm, preview) in [(6.4, false), (4.0, false), (11.0, false), (14.0, true)] {
        let mut flier = on_approach("R09", nm);
        let path = flier.suite.fms.final_path.unwrap();
        let out = flier.at.distance_nm(FIELD.moved(270.0, 0.5));
        flier.altitude_ft = path.height_ft(out);
        flier.vs_fpm = 0.0;
        flier.fly(0.05);
        let vdi = flier.suite.nav.vdi.unwrap();
        assert_eq!((vdi.kind, vdi.preview), (VerticalKind::Glidepath, preview));
        assert!(vdi.up.unwrap().abs() < 0.02, "{nm}: {:?}", vdi.up);
    }
    let path = on_approach("R09", 4.0).suite.fms.final_path.unwrap();
    assert!((path.height_ft(0.0) - path.elevation_ft - 50.0).abs() < 1e-6);
}

#[test]
fn a_previewed_glidepath_is_not_flown() {
    let mut flier = on_approach("R09", 14.0);
    for key in [AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach] {
        flier.send(Command::Afcs(key));
    }
    let out = flier.at.distance_nm(FIELD.moved(270.0, 0.5));
    flier.altitude_ft = flier.suite.fms.final_path.unwrap().height_ft(out);
    flier.fly(1.0);
    assert!(flier.suite.nav.vdi.unwrap().preview);
    assert_ne!(flier.suite.afcs.vertical, Vertical::Glidepath);
    assert_eq!(flier.suite.afcs.path_armed, Some(Vertical::Glidepath));
}

#[test]
fn a_glidepath_lost_past_the_final_fix_is_told_and_lateral_guidance_stays() {
    let mut flier = on_approach("R09", 5.0);
    assert_eq!(flier.suite.fms.phase_label(), "LPV");
    flier.fault = |sensed| sensed.gps.as_mut().unwrap().augmented = false;
    flier.fly(0.1);
    let lost = Vdi {
        kind: VerticalKind::Glidepath,
        up: None,
        preview: false,
    };
    assert_eq!(flier.suite.nav.vdi, Some(lost));
    assert_eq!(flier.suite.fms.phase_label(), "LNAV");
    assert!(flier.suite.nav.cdi.right.is_some());
    // Before the fix nothing has been lost that was being flown.
    let mut flier = on_approach("R09", 11.0);
    flier.fault = |sensed| sensed.gps.as_mut().unwrap().augmented = false;
    flier.fly(0.1);
    let vdi = flier.suite.nav.vdi;
    assert!(vdi.is_none_or(|vdi| vdi.kind == VerticalKind::Glideslope && vdi.preview));
}

#[test]
fn a_lost_glide_slope_is_told() {
    let mut flier = Flier::at(270.0, 8.0, 90.0);
    let nav = TunerId::Nav(0);
    flier.send(Command::Radio(RadioCommand::Active(nav, LOCALIZER_KHZ)));
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    flier.fault = |sensed| {
        let signal = sensed.nav[0].as_mut().unwrap();
        if let crate::sensed::NavGuidance::Localizer { up_deg, .. } = &mut signal.guidance {
            *up_deg = None;
        }
    };
    flier.fly(0.1);
    let vdi = flier.suite.nav.vdi.unwrap();
    assert_eq!((vdi.kind, vdi.up), (VerticalKind::Glideslope, None));
}

#[test]
fn a_scale_set_by_hand_gives_way_where_the_automatic_one_agrees() {
    let mut flier = Flier::at(270.0, 34.0, 90.0);
    let field = Box::new(point("KTST", PointKind::Airport, 0.0, 0.0));
    flier.send(Command::Plan(PlanCommand::DirectTo(field, None)));
    flier.send(Command::Plan(PlanCommand::Scale(CdiScale::Fixed(
        FlightPhase::Terminal,
    ))));
    flier.fly(0.1);
    let phase = |flier: &Flier| flier.suite.fms.guidance.unwrap().phase;
    assert_eq!(
        flier.suite.fms.scale,
        CdiScale::Fixed(FlightPhase::Terminal)
    );
    flier.at = FIELD.moved(270.0, 28.0);
    flier.fly(0.1);
    assert_eq!(phase(&flier), FlightPhase::Terminal);
    assert_eq!(flier.suite.fms.scale, CdiScale::Auto);
}

#[test]
fn minimums_are_near_then_reached_and_called_anew_after_a_climb() {
    let mut flier = Flier::at(270.0, 5.0, 90.0);
    flier.send(Command::Select(Select::Minimums(Some(2_000.0))));
    let stage = |flier: &mut Flier, altitude: f64, vs_fpm: f64| {
        flier.altitude_ft = altitude;
        flier.vs_fpm = vs_fpm;
        flier.fly(STEP_S);
        (
            flier.suite.alerts.minimums,
            heard(&flier.suite, Sound::Minimums),
        )
    };
    let flown = [
        (2_200.0, -500.0, MinimumsStage::Away, 0),
        (2_090.0, -500.0, MinimumsStage::Near, 0),
        (1_995.0, -500.0, MinimumsStage::Reached, 1),
        (2_040.0, 500.0, MinimumsStage::Reached, 1),
        (2_060.0, 500.0, MinimumsStage::Near, 1),
        // Down again without having climbed away: seen, and not called.
        (1_990.0, -500.0, MinimumsStage::Reached, 1),
        (2_060.0, 500.0, MinimumsStage::Near, 1),
        (2_160.0, 500.0, MinimumsStage::Away, 1),
        (2_090.0, 500.0, MinimumsStage::Away, 1),
        (1_990.0, -500.0, MinimumsStage::Reached, 2),
    ];
    for (altitude, vs, wanted, calls) in flown {
        assert_eq!(
            stage(&mut flier, altitude, vs),
            (wanted, calls),
            "{altitude}"
        );
    }
}

/// Eastbound over BRAVO, 20 miles before the airport, with a descent to 1500 feet.
fn descending(before_nm: f64) -> Flier {
    let mut flier = Flier::at(270.0, 24.0, 90.0);
    flier.altitude_ft = 3_000.0;
    for (ident, nm) in [("ALPHA", 35.0), ("BRAVO", 20.0), ("KTST", 0.0)] {
        insert(&mut flier, ident, nm);
    }
    flier.send(Command::Vnav(VnavCommand::Set(Some(VnavProfile {
        waypoint: "BRAVO".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 1_500.0,
        above_waypoint: false,
        before_nm,
    }))));
    flier.fly(0.2);
    flier
}

#[test]
fn a_descent_may_end_after_its_waypoint() {
    let mut flier = descending(-4.0);
    let to_target = |flier: &Flier| flier.suite.vnav.path.unwrap().to_target_nm;
    assert!(
        (to_target(&flier) - 8.0).abs() < 0.2,
        "{}",
        to_target(&flier)
    );
    flier.at = FIELD.moved(270.0, 19.0);
    flier.fly(1.0);
    assert_eq!(flier.suite.fms.active_index(), Some(2));
    assert!(
        (to_target(&flier) - 3.0).abs() < 0.2,
        "{}",
        to_target(&flier)
    );
}

#[test]
fn the_deviation_from_a_descent_ends_near_its_target() {
    let mut flier = descending(0.0);
    flier.fly(0.1);
    let path = flier.suite.vnav.path.unwrap();
    assert!(path.above_ft.is_some() && path.shown_above_ft().is_some());
    flier.altitude_ft = 1_690.0;
    flier.vs_fpm = 0.0;
    flier.fly(0.1);
    let path = flier.suite.vnav.path.unwrap();
    assert!(path.above_ft.is_some() && path.shown_above_ft().is_none());
}
