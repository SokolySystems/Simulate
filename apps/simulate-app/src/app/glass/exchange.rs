//! What the panel has in common with the rest of the simulator: one route with the
//! tablet, and the traffic the receiver hears.

use flightdeck_link::RouteWaypoint;
use sim_core::{SimInstant, TICKS_PER_SECOND, TickSpan};
use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};
use sim3x_avionics::sensed::Traffic;
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanPoint};
use tracing::warn;

use crate::efb_plan::{EfbWorkspace, RouteToken};
use crate::esc_menu::HubCatalog;
use crate::flight::Flight;
use crate::supervisor_rig::SupervisorRig;

/// The receiver reports the traffic this often.
const TRAFFIC_PERIOD: TickSpan = TickSpan::from_ticks(TICKS_PER_SECOND);
/// Two points of one name this close are the same, nautical miles.
const SAME_PLACE_NM: f64 = 3.0;

/// A point of a route, as either side has it.
type Place = (String, [f64; 2]);

/// What the panel and the rest of the simulator last had in common.
#[derive(Default)]
pub(in crate::app) struct GlassExchange {
    /// The panel installed, by its number; a new one knows no route.
    deck: Option<u32>,
    panel: Vec<Place>,
    tablet: Vec<Place>,
    heard: Option<SimInstant>,
    pub(super) sound: super::sound::GlassSound,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) navdata: super::navdata::Loading,
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) link: super::link::GlassLink,
}

impl GlassExchange {
    /// Keeps one route on the panel and the tablet: the one that was changed goes to the
    /// other. Returns whether the tablet's changed.
    pub(super) fn share_route(
        &mut self,
        flight: &mut Flight,
        tablet: &mut EfbWorkspace,
        catalog: &HubCatalog,
    ) -> bool {
        let Some(suite) = flight.glass() else {
            return false;
        };
        let (on_panel, on_tablet) = (panel_route(suite), tablet_route(tablet));
        let deck = Some(flight.glass_number());
        if self.deck != deck {
            self.deck = deck;
            self.panel.clone_from(&on_panel);
            self.tablet.clear();
        }
        if on_panel != self.panel {
            let points: Vec<RouteWaypoint> = suite.fms.plan.points.iter().map(waypoint).collect();
            let engaged = tablet.autopilot.is_engaged();
            if points.is_empty() {
                tablet.tokens.clear();
                tablet.selected_chip = None;
                tablet.progress = Default::default();
            } else {
                tablet.apply_panel_route(&points, catalog, engaged);
            }
            self.panel = on_panel;
            self.tablet = tablet_route(tablet);
            return true;
        }
        if on_tablet != self.tablet {
            let plan = plan_of(&tablet.tokens, flight.glass_database().as_ref());
            let replace = Command::Plan(PlanCommand::Replace(Box::new(plan)));
            if let Err(refusal) = flight.command_glass(replace) {
                warn!(?refusal, "the panel refused the tablet's route");
            }
            self.panel = flight.glass().map(panel_route).unwrap_or_default();
            self.tablet = on_tablet;
        }
        false
    }

    /// Gives the panel's receiver the aircraft on the air, as often as it reports them.
    pub(super) fn hear_traffic(&mut self, flight: &mut Flight, air: &SupervisorRig) {
        let now = flight.now();
        let recent = |heard: SimInstant| now >= heard && now < heard.advanced(TRAFFIC_PERIOD);
        if self.heard.is_some_and(recent) {
            return;
        }
        self.heard = Some(now);
        let now_us = now.duration_since(SimInstant::START).as_seconds() * 1e6;
        flight.hear_traffic(traffic(air, now_us));
    }
}

fn traffic(air: &SupervisorRig, now_us: f64) -> Vec<Traffic> {
    let mut heard = Vec::new();
    for handle in air.belief_surveillance().snapshots() {
        let track = handle.snapshot();
        let Some(position) = track.position.as_ref().filter(|_| !track.ownship_shadow) else {
            continue;
        };
        let velocity = track.velocity.as_ref().map(|v| v.value);
        let airborne = track.air_ground.and_then(|state| state.value.is_airborne());
        heard.push(Traffic {
            ident: track.callsign.as_ref().map_or_else(
                || format!("{:06X}", track.key.address),
                |callsign| callsign.value.text.trim().to_owned(),
            ),
            at: LatLon::new(position.value.latitude_deg, position.value.longitude_deg),
            altitude_ft: track.pressure_altitude_ft.map(|feet| f64::from(feet.value)),
            geometric_ft: track.geometric_altitude_ft.map(|feet| f64::from(feet.value)),
            vs_fpm: velocity
                .and_then(|v| v.vertical_rate_fpm)
                .map_or(0.0, f64::from),
            track_deg: velocity.and_then(|v| v.track_angle_deg_true.or(v.heading_deg)),
            ground_speed_kt: velocity.and_then(|v| v.ground_speed_kt).unwrap_or(0.0),
            on_ground: airborne == Some(false),
            vehicle: false,
            age_s: ((now_us - track.last_observed_at_micros as f64) / 1e6).max(0.0),
        });
    }
    heard
}

fn panel_route(suite: &Suite) -> Vec<Place> {
    let place = |p: &PlanPoint| {
        (
            p.point.ident.clone(),
            [p.point.at.lat_deg, p.point.at.lon_deg],
        )
    };
    suite.fms.plan.points.iter().map(place).collect()
}

fn tablet_route(tablet: &EfbWorkspace) -> Vec<Place> {
    let place = |token: &RouteToken| (token.ident(), [token.lat_deg, token.lon_deg]);
    tablet.tokens.iter().map(place).collect()
}

fn waypoint(point: &PlanPoint) -> RouteWaypoint {
    RouteWaypoint {
        ident: point.point.ident.clone(),
        latitude_deg: point.point.at.lat_deg,
        longitude_deg: point.point.at.lon_deg,
        has_coords: true,
        altitude_constraint: None,
    }
}

/// The plan through `tokens`: the database's points where it has them, and points of the
/// pilot's own elsewhere.
fn plan_of(tokens: &[RouteToken], database: &dyn NavDb) -> FlightPlan {
    let point = |token: &RouteToken| {
        let (ident, at) = (token.ident(), LatLon::new(token.lat_deg, token.lon_deg));
        let known = database.named(&ident, at);
        let near = |point: &NavPoint| at.distance_nm(point.at) < SAME_PLACE_NM;
        PlanPoint::new(known.into_iter().find(near).unwrap_or_else(|| NavPoint {
            ident,
            name: String::new(),
            region: String::new(),
            kind: PointKind::User,
            at,
            elevation_ft: None,
            khz: None,
            longest_runway_ft: None,
            towered: false,
        }))
    };
    FlightPlan {
        name: None,
        points: tokens.iter().map(point).collect(),
        procedures: Vec::new(),
    }
}
