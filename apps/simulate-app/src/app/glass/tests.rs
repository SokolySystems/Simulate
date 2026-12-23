//! One route on the panel and the tablet, and the panel on another device.

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit};

use super::GlassExchange;
use crate::efb_plan::{EfbWorkspace, parse_single_token};
use crate::esc_menu::HubCatalog;
use crate::flight::Flight;
use crate::vehicles::FreeFlightVehicle;

fn glass_flight() -> Flight {
    let mut flight = Flight::new().unwrap();
    flight
        .select_vehicle(FreeFlightVehicle::JsbsimC172)
        .unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight
}

fn on_panel(flight: &Flight) -> Vec<String> {
    let points = &flight.glass().unwrap().fms.plan.points;
    points.iter().map(|p| p.point.ident.clone()).collect()
}

fn on_tablet(tablet: &EfbWorkspace) -> Vec<String> {
    tablet.tokens.iter().map(|token| token.ident()).collect()
}

#[test]
fn a_change_of_the_route_on_one_reaches_the_other() {
    let mut flight = glass_flight();
    let catalog = HubCatalog::with_global_airports();
    let (mut tablet, mut both) = (EfbWorkspace::default(), GlassExchange::default());
    for ident in ["KDOV", "ENO", "KPHL"] {
        let id = tablet.alloc_fix_id();
        let token = parse_single_token(ident, id, &catalog).unwrap();
        tablet.tokens.push(token);
    }
    assert!(!both.share_route(&mut flight, &mut tablet, &catalog));
    assert_eq!(on_panel(&flight), ["KDOV", "ENO", "KPHL"]);

    let remove = Command::Plan(PlanCommand::Edit(PlanEdit::Remove(1)));
    flight.command_glass(remove).unwrap();
    assert!(both.share_route(&mut flight, &mut tablet, &catalog));
    assert_eq!(on_tablet(&tablet), ["KDOV", "KPHL"]);
    assert!(!both.share_route(&mut flight, &mut tablet, &catalog));
    assert_eq!(on_panel(&flight), ["KDOV", "KPHL"], "it does not come back");

    let clear = Command::Plan(PlanCommand::Clear);
    flight.command_glass(clear).unwrap();
    assert!(both.share_route(&mut flight, &mut tablet, &catalog));
    assert!(tablet.tokens.is_empty());
}

#[test]
fn a_new_panel_gets_the_route_of_the_tablet() {
    let mut flight = glass_flight();
    let catalog = HubCatalog::with_global_airports();
    let (mut tablet, mut both) = (EfbWorkspace::default(), GlassExchange::default());
    let id = tablet.alloc_fix_id();
    let token = parse_single_token("KPHL", id, &catalog).unwrap();
    tablet.tokens.push(token);
    both.share_route(&mut flight, &mut tablet, &catalog);
    flight.select_livery("c172s", "n172sp").unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight
        .select_vehicle(FreeFlightVehicle::JsbsimC172)
        .unwrap();
    both.share_route(&mut flight, &mut tablet, &catalog);
    assert_eq!(on_panel(&flight), ["KPHL"]);
    assert_eq!(on_tablet(&tablet), ["KPHL"]);
}

#[cfg(not(target_arch = "wasm32"))]
mod by_hand;

#[cfg(not(target_arch = "wasm32"))]
mod on_another_device {
    use std::time::Duration;

    use sim_core::ControlInputs;
    use sim_glass_link::Station;
    use sim_scenario::SimTimeScale;
    use sim3x_avionics::command::{Command, Select};
    use sim3x_avionics::sensed::Yoke;
    use sim3x_panel::{CrewAction, PROTOCOL, Received};

    use super::super::link::GlassLink;
    use super::glass_flight;
    use crate::flight::Flight;

    const PATIENCE: Duration = Duration::from_secs(20);

    struct Beside {
        flight: Flight,
        link: GlassLink,
        station: Station<Received, CrewAction>,
    }

    impl Beside {
        fn new() -> Self {
            let (link, address) = GlassLink::on_any_port();
            let station = Station::connect_blocking(address, PROTOCOL, PATIENCE).unwrap();
            Self {
                flight: glass_flight(),
                link,
                station,
            }
        }

        /// Flies until the device shows avionics that are `as_wanted`.
        fn until(&mut self, as_wanted: impl Fn(&Received) -> bool) -> Received {
            for _ in 0..2_000 {
                self.flight
                    .advance_by(0.02, ControlInputs::default(), SimTimeScale::RealTime)
                    .unwrap();
                self.link.step(&mut self.flight);
                let shown = self.station.latest_blocking(Duration::from_millis(5));
                if let Some(shown) = shown.filter(&as_wanted) {
                    return shown;
                }
                assert!(self.station.ended().is_none());
            }
            panic!("the device never showed that");
        }
    }

    #[test]
    fn it_shows_the_avionics_and_its_crew_works_them() {
        let mut beside = Beside::new();
        let shown = beside.until(|shown| shown.suite.sensed.gps.is_some());
        assert_eq!(shown.suite.aircraft.registration, "N642SP");
        let turn = Command::Select(Select::TurnHeading(10));
        let before = shown.suite.selections.heading_deg;
        beside.station.send(&CrewAction::Command(turn)).unwrap();
        let after = beside.until(|shown| shown.suite.selections.heading_deg != before);
        let turned = (after.suite.selections.heading_deg - before).rem_euclid(360.0);
        assert!((turned - 10.0).abs() < 1e-6, "{turned}");
        assert_eq!(
            beside.flight.glass().unwrap().selections.heading_deg,
            after.suite.selections.heading_deg
        );
    }

    #[test]
    fn a_disconnect_button_held_there_is_let_go_of_when_it_leaves() {
        let mut beside = Beside::new();
        let held = Yoke {
            disconnect: true,
            trim: 0,
        };
        beside.station.send(&CrewAction::Hold(held)).unwrap();
        while beside.flight.glass_yoke() != held {
            beside.until(|_| true);
        }
        let Beside {
            mut flight,
            mut link,
            station,
        } = beside;
        drop(station);
        let began = std::time::Instant::now();
        while link.has_stations() {
            assert!(began.elapsed() < PATIENCE);
            std::thread::yield_now();
        }
        while flight.glass_yoke() == held {
            assert!(began.elapsed() < PATIENCE);
            link.step(&mut flight);
        }
    }
}
