//! One route in installed avionics and on the tablet.

use flightdeck_ownship::RouteWaypoint;
use sim_avionics_bay::{InstalledAvionics, RoutePoint};

use crate::efb_plan::EfbWorkspace;
use crate::esc_menu::HubCatalog;
use crate::flight::Flight;

/// The route in use in the avionics and the one on the tablet, as they last were. Each may
/// write a point its own way, and the avionics may have been offered a route that is not yet
/// in use, so they are known apart.
#[derive(Default)]
pub(super) struct RouteExchange {
    /// The set of avionics, by its number; a new one knows no route.
    unit: Option<u32>,
    avionics: Vec<RoutePoint>,
    tablet: Vec<RoutePoint>,
}

impl RouteExchange {
    /// Keeps one route in the avionics and on the tablet: a change of the one in use is shown
    /// on the tablet, and a change on the tablet is offered to the avionics. Avionics without
    /// routes leave the tablet its own. Returns whether the tablet's changed.
    pub(super) fn share(
        &mut self,
        flight: &mut Flight,
        tablet: &mut EfbWorkspace,
        catalog: &HubCatalog,
    ) -> bool {
        let unit = flight.avionics_id().map(|id| id.number);
        let Some(avionics) = flight.avionics_mut() else {
            return false;
        };
        let Some(installed) = avionics.route() else {
            return false;
        };
        let on_tablet = tablet_route(tablet);
        if self.unit != unit {
            self.unit = unit;
            // The tablet's route is offered to them, unless only the avionics remember one.
            self.avionics.clone_from(&installed);
            self.tablet.clear();
            if on_tablet.is_empty() {
                self.avionics.clear();
            }
        }
        if installed != self.avionics {
            show_on_tablet(&installed, tablet, catalog);
            self.avionics = installed;
            self.tablet = tablet_route(tablet);
            return true;
        }
        if on_tablet != self.tablet {
            avionics.offer_route(&on_tablet);
            self.avionics = avionics.route().unwrap_or_default();
            self.tablet = on_tablet;
        }
        false
    }
}

/// What the pilot reads on the `tablet` once the autopilot of the avionics of `flight` has
/// taken over. A route is named only where the tablet has one and the avionics can.
pub(super) fn flown_on(flight: &Flight, tablet: &EfbWorkspace) -> &'static str {
    let on_tablet = tablet_route(tablet);
    let installed = flight.avionics().and_then(InstalledAvionics::route);
    let Some(installed) = installed.filter(|_| !on_tablet.is_empty()) else {
        return "AUTOPILOT IS ON THE PANEL";
    };
    let names = |route: Vec<RoutePoint>| route.into_iter().map(|point| point.ident);
    if names(installed).eq(names(on_tablet)) {
        "AUTOPILOT IS ON THE PANEL, WITH THIS ROUTE"
    } else {
        "AUTOPILOT IS ON THE PANEL: ACCEPT THE ROUTE THERE"
    }
}

fn tablet_route(tablet: &EfbWorkspace) -> Vec<RoutePoint> {
    let points = tablet.tokens.iter().map(|token| RoutePoint {
        ident: token.ident(),
        latitude_deg: token.lat_deg,
        longitude_deg: token.lon_deg,
    });
    points.collect()
}

fn show_on_tablet(route: &[RoutePoint], tablet: &mut EfbWorkspace, catalog: &HubCatalog) {
    if route.is_empty() {
        tablet.tokens.clear();
        tablet.selected_chip = None;
        tablet.progress = Default::default();
        return;
    }
    let points: Vec<RouteWaypoint> = route
        .iter()
        .map(|point| RouteWaypoint {
            ident: point.ident.clone(),
            latitude_deg: point.latitude_deg,
            longitude_deg: point.longitude_deg,
            has_coords: true,
            altitude_constraint: None,
        })
        .collect();
    let engaged = tablet.autopilot.is_engaged();
    tablet.apply_panel_route(&points, catalog, engaged);
}
