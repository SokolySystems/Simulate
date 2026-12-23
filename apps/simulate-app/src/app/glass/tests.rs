//! One route on the panel and the tablet.

use sim3x::command::Command;
use sim3x::suite::fms::PlanCommand;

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

    flight.command_glass(Command::Plan(PlanCommand::Remove(1)));
    assert!(both.share_route(&mut flight, &mut tablet, &catalog));
    assert_eq!(on_tablet(&tablet), ["KDOV", "KPHL"]);
    assert!(!both.share_route(&mut flight, &mut tablet, &catalog));
    assert_eq!(on_panel(&flight), ["KDOV", "KPHL"], "it does not come back");

    flight.command_glass(Command::Plan(PlanCommand::Clear));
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
