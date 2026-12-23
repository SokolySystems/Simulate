//! What the display shows and lets the crew do about terrain and traffic.

mod colours;
mod terrain;
mod traffic;
mod weather;

use sim3x_avionics::command::{AlertCommand, Command};
use sim3x_avionics::sensed::{Sensed, Traffic};

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Page, Popup};

/// An aircraft that flies as the crew's does, `nm` away, `right_deg` to the right of its
/// track and `above_ft` higher.
fn other(sensed: &Sensed, ident: &str, [nm, right_deg, above_ft]: [f64; 3]) -> Traffic {
    let fix = sensed.gps.unwrap();
    Traffic {
        ident: ident.to_owned(),
        at: fix.at.moved(fix.track_deg + right_deg, nm),
        altitude_ft: Some(sensed.air.unwrap().pressure_alt_ft + above_ft),
        track_deg: Some(fix.track_deg),
        ground_speed_kt: fix.ground_speed_kt,
        ..Traffic::default()
    }
}

/// The crew with only the traffic `heard` around it.
fn among(heard: fn(&mut Sensed)) -> Crew {
    let mut crew = Crew::aboard();
    crew.flier.fault = heard;
    crew.pass(0.2);
    crew
}

fn silence(command: AlertCommand) -> Act {
    Act::Send(Command::Alert(command))
}

/// Flying low toward rising hills, once the avionics have seen them.
fn over_hills() -> Crew {
    use sim3x_avionics::navdata::NavDb;
    let mut crew = Crew::aboard();
    let hills = sim3x_avionics::demo::FIELD.moved(270.0, 30.0);
    crew.flier.at = hills;
    crew.flier.altitude_ft = crew.flier.world.terrain_ft(hills).unwrap() + 80.0;
    crew.flier.fault = |sensed| sensed.traffic = Some(Vec::new());
    crew.pass(3.0);
    assert!(crew.flier.suite.hazards.terrain.is_some());
    crew
}

/// Vectored to the final course of the first approach of the airport ahead.
fn on_approach() -> Crew {
    use sim3x_avionics::suite::fms::PlanCommand;
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::Instead(Popup::Procedures { .. })));
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Procedure { .. })));
    crew.tap_on(|act| match act {
        Act::All(acts) => acts.iter().any(|act| {
            matches!(
                act,
                Act::Send(Command::Plan(PlanCommand::Load { activate: true, .. }))
            )
        }),
        _ => false,
    });
    crew.flier.send(Command::Plan(PlanCommand::VectorsToFinal));
    crew.pass(0.2);
    crew
}

#[test]
fn a_window_comes_up_over_a_page_and_over_the_full_flight_display() {
    let window = silence(AlertCommand::SilenceTerrain);
    let mut crew = over_hills();
    assert!(crew.offers(|act| *act == window));
    crew.unit.state.split = false;
    crew.look();
    assert!(crew.offers(|act| *act == window));
    // Its own page shows the alert itself.
    crew.unit.state.show(Page::Terrain);
    crew.look();
    assert!(!crew.offers(|act| *act == window));
}

#[test]
fn touching_the_window_puts_it_and_the_voice_away_on_every_display() {
    let mut crew = over_hills();
    crew.tap(&silence(AlertCommand::SilenceTerrain));
    assert!(crew.flier.suite.hazards.terrain_silenced);
    assert!(!crew.offers(|act| *act == silence(AlertCommand::SilenceTerrain)));
}

#[test]
fn the_traffic_window_stays_away_while_taxiing_and_on_the_approach() {
    let window = silence(AlertCommand::SilenceTraffic);
    let mut crew = among(|sensed| {
        sensed.traffic = Some(vec![other(sensed, "N1", [0.15, 10.0, 200.0])]);
    });
    assert!(crew.flier.suite.hazards.traffic_alert().is_some());
    assert!(crew.offers(|act| *act == window));
    crew.flier
        .suite
        .sensed
        .gps
        .as_mut()
        .unwrap()
        .ground_speed_kt = 25.0;
    crew.look();
    assert!(!crew.offers(|act| *act == window));
    let mut crew = on_approach();
    crew.flier.fault = |sensed| {
        sensed.traffic = Some(vec![other(sensed, "N1", [0.15, 10.0, 200.0])]);
    };
    crew.pass(0.2);
    assert!(crew.flier.suite.hazards.traffic_alert().is_some());
    assert!(!crew.offers(|act| *act == window));
}

#[test]
fn the_menu_key_still_opens_the_menu_over_an_alert() {
    let mut crew = over_hills();
    crew.key(Key::Menu);
    assert!(crew.top().is_some());
    assert!(!crew.offers(|act| *act == silence(AlertCommand::SilenceTerrain)));
}
