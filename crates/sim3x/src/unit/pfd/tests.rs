//! Where the way ahead, the roll limits and the angle of attack are drawn, against what the
//! avionics measure.

use sim_glass::{Rect, Theme};

use sim3x_avionics::Command;
use sim3x_avionics::command::{NavCommand, RadioCommand, Select, TunerId, VnavCommand};
use sim3x_avionics::demo::{FIELD, Flier, LOCALIZER_KHZ, VOR_KHZ};
use sim3x_avionics::earth::FEET_PER_NM;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::nav::NavSource;
use sim3x_avionics::suite::vnav::VnavProfile;

use super::Layout;
use super::eye::Eye;
use super::incidence::steps;
use super::pathways::{Gate, gates};
use super::roll::limit_deg;

fn layout() -> Layout {
    Layout::new(Rect::new(157.0, 60.0, 1_123.0, 684.0))
}

fn ahead(flier: &Flier) -> Vec<Gate> {
    let eye = Eye::of(&flier.suite, &layout()).unwrap();
    gates(&flier.suite, &eye)
}

/// `nm` before the runway on the way of the approach `key`.
fn on_approach(key: &str, nm: f64, altitude_ft: f64) -> Flier {
    let mut flier = Flier::at(270.0, nm, 90.0);
    flier.altitude_ft = altitude_ft;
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
    let leg = PlanCommand::ActivateLeg(next.unwrap());
    flier.send(Command::Plan(leg));
    flier.send(Command::Select(Select::Altitude(5_000.0)));
    flier.fly(0.2);
    flier
}

/// The aircraft is put in the middle of `gate`, level.
fn put_in(flier: &mut Flier, gate: &Gate) {
    flier.at = gate.centre;
    flier.altitude_ft = gate.altitude_ft;
    flier.fly(0.1);
}

#[test]
fn an_aircraft_in_a_gate_of_the_glidepath_has_no_deviation() {
    let mut flier = on_approach("R09", 6.2, 2_000.0);
    let way = ahead(&flier);
    assert!(way.len() >= 4, "{}", way.len());
    for gate in &way {
        put_in(&mut flier, gate);
        let nav = &flier.suite.nav;
        let (up, right) = (nav.vdi.unwrap().up.unwrap(), nav.cdi.right.unwrap());
        assert!(up.abs() < 0.04 && right.abs() < 0.04, "{up} {right}");
    }
}

#[test]
fn an_aircraft_in_a_gate_of_the_localizer_has_no_deviation() {
    let mut flier = on_approach("I09", 6.2, 2_000.0);
    let tune = RadioCommand::Active(TunerId::Nav(0), LOCALIZER_KHZ);
    flier.send(Command::Radio(tune));
    let source = NavCommand::Source(NavSource::Vloc(0));
    flier.send(Command::Nav(source));
    flier.fly(0.2);
    let way = ahead(&flier);
    assert!(way.len() >= 4 && way.iter().all(|gate| gate.colour == Theme::GREEN));
    for gate in &way {
        put_in(&mut flier, gate);
        let nav = &flier.suite.nav;
        let (up, right) = (nav.vdi.unwrap().up.unwrap(), nav.cdi.right.unwrap());
        assert!(up.abs() < 0.04 && right.abs() < 0.06, "{up} {right}");
    }
}

#[test]
fn the_gates_follow_each_other_and_change_colour_at_the_fix() {
    let flier = on_approach("R09", 7.4, 2_100.0);
    let way = ahead(&flier);
    let out: Vec<_> = way.iter().map(|g| g.centre.distance_nm(FIELD)).collect();
    assert!(out.is_sorted_by(|near, far| near > far), "{out:?}");
    for (gate, nm) in way.iter().zip(&out) {
        let expected = if *nm > 6.49 {
            Theme::MAGENTA
        } else {
            Theme::WHITE
        };
        assert_eq!(gate.colour, expected, "{nm}");
        assert!(!gate.pointed);
    }
    let fix = out.iter().position(|nm| (nm - 6.5).abs() < 0.01).unwrap();
    // The gate at the fix is on the path that goes down from there to the runway.
    let down = way[fix].altitude_ft - way[fix + 1].altitude_ft;
    let further = way[fix + 1].altitude_ft - way[fix + 2].altitude_ft;
    assert!((down - further).abs() < 1.0, "{down} {further}");
    let heights = way.iter().map(|gate| gate.altitude_ft);
    assert!(heights.is_sorted_by(|before, after| before >= after));
}

#[test]
fn gates_off_the_way_point_and_are_more() {
    let mut flier = on_approach("R09", 11.0, 2_100.0);
    flier.send(Command::Select(Select::Altitude(2_100.0)));
    flier.fly(0.1);
    let on = ahead(&flier);
    // Far out the glidepath is above the altitude selected, which the gates keep.
    let level = |gate: &Gate| (gate.altitude_ft - 2_100.0).abs() < 1.0;
    assert!(on.iter().all(level));
    flier.at = flier.at.moved(0.0, 0.5);
    flier.fly(0.1);
    let off = ahead(&flier);
    assert!(on.len() == 4 && off.len() > 4, "{} {}", on.len(), off.len());
    assert!(on.iter().all(|gate| !gate.pointed));
    let own = off.iter().filter(|gate| gate.colour == Theme::MAGENTA);
    assert!(own.clone().count() > 0 && own.clone().all(|gate| gate.pointed));
}

#[test]
fn a_descent_of_the_plan_leaves_the_gates_at_the_selected_altitude() {
    let mut flier = Flier::touring();
    flier.send(Command::Select(Select::Altitude(3_000.0)));
    flier.fly(0.2);
    let ident = flier.suite.fms.leg.as_ref().unwrap().to.point.ident.clone();
    let descent = VnavProfile {
        waypoint: ident,
        rate_fpm: 500.0,
        altitude_ft: 1_000.0,
        above_waypoint: false,
        before_nm: 0.0,
    };
    // Eight minutes at this speed are the way down: the aircraft is close above its start.
    flier.send(Command::Vnav(VnavCommand::Set(Some(descent))));
    let to = flier.suite.fms.leg.as_ref().unwrap().to.point.at;
    flier.at = to.moved(to.course_deg(flier.at), 5.0);
    flier.fly(0.2);
    assert!(flier.suite.vnav.path.is_some(), "the descent is under way");
    let way = ahead(&flier);
    let eye = Eye::of(&flier.suite, &layout()).unwrap();
    let selected = 3_000.0 - flier.suite.flight.altitude_ft.unwrap() + eye.altitude_ft;
    assert!(way.len() >= 4);
    assert!(
        way.iter()
            .all(|gate| (gate.altitude_ft - selected).abs() < 1.0)
    );
}

#[test]
fn a_gate_is_no_wider_than_half_the_full_scale() {
    for nm in [11.0, 6.0, 3.0, 1.5] {
        let flier = on_approach("R09", nm, 1_500.0);
        let scale_ft = flier.suite.fms.guidance.unwrap().full_scale_nm * FEET_PER_NM;
        for gate in ahead(&flier) {
            let wide = gate.half_wide_ft * 2.0;
            assert!(wide <= 700.0 && wide <= scale_ft / 2.0 + 1.0, "{wide}");
        }
    }
}

#[test]
fn along_a_radial_and_without_a_plan_there_are_no_gates() {
    let mut flier = Flier::touring();
    assert!(!ahead(&flier).is_empty());
    let tune = RadioCommand::Active(TunerId::Nav(0), VOR_KHZ);
    flier.send(Command::Radio(tune));
    flier.send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    flier.fly(0.2);
    assert!(flier.suite.nav.cdi.right.is_some() && ahead(&flier).is_empty());
    assert!(ahead(&Flier::at(270.0, 9.0, 90.0)).is_empty());
}

#[test]
fn a_place_straight_ahead_stands_over_the_nose_at_its_angle() {
    let mut flier = Flier::at(270.0, 9.0, 90.0);
    flier.fly(0.1);
    let at = layout();
    let eye = Eye::of(&flier.suite, &at).unwrap();
    let level = eye.sight(0.0, 0.0).unwrap();
    let pitch = flier.suite.sensed.attitude.unwrap().pitch_deg as f32;
    let horizon = at.centre.y + pitch * super::PX_PER_DEG;
    assert!((level.x - at.centre.x).abs() < 0.1 && (level.y - horizon).abs() < 0.5);
    let ahead = eye.at.moved(flier.heading_true, 3.0);
    let higher = eye.place(ahead, eye.altitude_ft + 1_000.0).unwrap();
    assert!((higher.x - at.centre.x).abs() < 0.5 && higher.y < level.y - 40.0);
    let behind = eye.at.moved(flier.heading_true + 180.0, 3.0);
    assert!(eye.place(behind, eye.altitude_ft).is_none());
}

#[test]
fn the_roll_bars_move_in_while_the_protection_pushes() {
    let mut flier = Flier::at(270.0, 9.0, 90.0);
    let [on, off] = flier.suite.aircraft.autopilot.protected_bank_deg;
    flier.fly(1.0);
    assert_eq!(limit_deg(&flier.suite), (on, false));
    flier.hands = Some([on + 5.0, 2.0]);
    flier.roll_deg = on + 5.0;
    flier.fly(1.0);
    assert_eq!(limit_deg(&flier.suite), (off, true));
}

#[test]
fn the_angle_of_attack_goes_through_all_steps_in_order() {
    let shown: Vec<_> = (0..=100).map(|aoa| steps(f64::from(aoa) / 100.0)).collect();
    assert!(shown.is_sorted());
    let mut seen = shown.clone();
    seen.dedup();
    assert_eq!(seen, (0..=10).collect::<Vec<_>>());
}
