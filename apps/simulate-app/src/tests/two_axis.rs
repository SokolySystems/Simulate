//! Avionics made up for the tests: a two-axis autopilot that holds a heading or flies a
//! route at one height, and remembers its route, with a navigation receiver on one channel.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod panel;

use std::cell::RefCell;
use std::rc::Rc;

use glam::DVec3;
use mbd_airdata::cas_from_impact_pressure_m_s;
use sim_avionics_bay::{
    AvionicsMaker, AxisDemand, Fault, Ground, InstalledAvionics, PanelControl, PanelKey, PowerOn,
    Readings, RoutePoint, ServoDemand, Signal, Tail,
};
use sim_core::{TICKS_PER_SECOND, TickSpan};
use sim_geo::Geodetic;
use sim_navaids::{NavReceiver, Reception, RunwayInUse};

use crate::world_surface::WorldSurfaceHandle;

/// Steps a second, which no other clock of the app shares.
pub(crate) const STEP_HZ: u64 = 25;
/// The turn of the selected heading by one key press, degrees.
pub(crate) const KEY_TURN_DEG: f64 = 10.0;
/// What the receiver is tuned to: the VOR at Smyrna, Delaware.
pub(crate) const TUNED_KHZ: u32 = 111_400;
/// The fault that takes the autopilot's gyro away.
pub(crate) const GYRO: &str = "gyro";
/// A point of the route is reached this close to it, metres.
const REACHED_M: f64 = 500.0;
const EARTH_M_PER_DEG: f64 = 111_320.0;

/// What the set makes of its last readings.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Seen {
    pub(crate) heading_deg: f64,
    pub(crate) altitude_m: f64,
    pub(crate) climb_m_s: f64,
    pub(crate) airspeed_m_s: Option<f64>,
    pub(crate) temperature_k: Option<f64>,
    pub(crate) above_ground_m: Option<f64>,
    pub(crate) traffic: Vec<(String, f64)>,
    pub(crate) servos_ready: bool,
    pub(crate) station: Option<Reception>,
    pub(crate) runway: Option<RunwayInUse>,
    /// Nobody held the elevation surface while the set was reading.
    pub(crate) surface_free: bool,
    pub(crate) fix_present: bool,
    pub(crate) satellites_in_view: usize,
    pub(crate) satellites_sought: usize,
}

/// Everything the set knows, to compare two of them by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct State {
    pub(crate) registration: String,
    pub(crate) on_for_s: f64,
    pub(crate) steps: u64,
    pub(crate) seen: Option<Seen>,
    pub(crate) flying: bool,
    pub(crate) selected_deg: f64,
    pub(crate) follows_route: bool,
    pub(crate) route: Vec<RoutePoint>,
    /// It knows what a route is.
    has_routes: bool,
    /// The crew is asked before a route that is offered comes into use.
    pub(crate) asks_first: bool,
    pub(crate) offered: Vec<RoutePoint>,
    pub(crate) active: usize,
    pub(crate) keys: Vec<PanelKey>,
    /// The push-to-talk key is held.
    pub(crate) talking: bool,
    pub(crate) gyro_failed: bool,
    /// It tests itself and does not engage until it is done.
    pub(crate) testing: bool,
    /// How often it was asked to fly on for another autopilot.
    pub(crate) handed_over: u32,
    /// The signals it was given with its power.
    pub(crate) told_of: Vec<Signal>,
    /// What a set that brought controls was told at each step.
    pub(crate) controls: Vec<Vec<Option<f64>>>,
    held_m: f64,
    pitch_deg: f64,
}

/// One set of the avionics.
#[derive(Clone)]
pub(crate) struct TwoAxis {
    pub(crate) state: State,
    pub(crate) ground: Ground,
    receiver: NavReceiver,
    shelf: Rc<Shelf>,
}

/// What the maker keeps between two sets, and what it saw of them.
#[derive(Default)]
pub(crate) struct Shelf {
    route: RefCell<Vec<RoutePoint>>,
    log: RefCell<Vec<String>>,
    /// The elevation surface, for a test to watch who holds it.
    pub(crate) surface: RefCell<Option<WorldSurfaceHandle>>,
}

/// Equips the aircraft that wear one livery.
pub(crate) struct TwoAxisMaker {
    livery: &'static str,
    has_routes: bool,
    controls: Vec<PanelControl>,
    pub(crate) shelf: Rc<Shelf>,
}

impl TwoAxisMaker {
    pub(crate) fn for_livery(livery: &'static str) -> Self {
        Self {
            livery,
            has_routes: true,
            controls: Vec::new(),
            shelf: Rc::default(),
        }
    }

    /// The same maker of sets that bring these `controls`.
    pub(crate) fn with_controls(mut self, controls: Vec<PanelControl>) -> Self {
        self.controls = controls;
        self
    }

    /// The same maker of sets that have no routes.
    pub(crate) fn without_routes(mut self) -> Self {
        self.has_routes = false;
        self
    }
}

impl Shelf {
    /// When sets were switched on and off, in words.
    pub(crate) fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl AvionicsMaker for TwoAxisMaker {
    fn fits(&self, tail: &Tail<'_>) -> bool {
        tail.aircraft == "c172s" && tail.livery == self.livery
    }

    fn controls(&self, _tail: &Tail<'_>) -> Vec<PanelControl> {
        self.controls.clone()
    }

    fn switch_on(&self, tail: &Tail<'_>, power: PowerOn) -> Box<dyn InstalledAvionics> {
        let on = format!("{} on", tail.registration);
        self.shelf.log.borrow_mut().push(on);
        Box::new(TwoAxis {
            state: State {
                registration: tail.registration.to_owned(),
                on_for_s: power.on_for_s,
                steps: 0,
                seen: None,
                flying: false,
                selected_deg: 0.0,
                follows_route: false,
                route: self.shelf.route.borrow().clone(),
                has_routes: self.has_routes,
                asks_first: false,
                offered: Vec::new(),
                active: 0,
                keys: Vec::new(),
                talking: false,
                gyro_failed: false,
                testing: false,
                handed_over: 0,
                told_of: power.signals.to_vec(),
                controls: Vec::new(),
                held_m: 0.0,
                pitch_deg: 0.0,
            },
            ground: power.ground,
            receiver: NavReceiver::default(),
            shelf: Rc::clone(&self.shelf),
        })
    }
}

impl TwoAxis {
    /// The set behind the trait.
    pub(crate) fn of(avionics: &dyn InstalledAvionics) -> &Self {
        let any: &dyn std::any::Any = avionics;
        any.downcast_ref().unwrap()
    }

    /// The set behind the trait, to work it.
    pub(crate) fn of_mut(avionics: &mut dyn InstalledAvionics) -> &mut Self {
        let any: &mut dyn std::any::Any = avionics;
        any.downcast_mut().unwrap()
    }

    /// Has the autopilot hold `heading_deg` at the present height.
    pub(crate) fn hold(&mut self, heading_deg: f64) {
        self.state.selected_deg = heading_deg.rem_euclid(360.0);
        self.state.follows_route = false;
        self.engage();
    }

    /// The crew takes the route that is offered into use.
    pub(crate) fn accept_route(&mut self) {
        self.use_route(&self.state.offered.clone());
        self.state.offered.clear();
    }

    /// The crew enters a route by hand, or clears it.
    pub(crate) fn use_route(&mut self, points: &[RoutePoint]) {
        self.state.route = points.to_vec();
        self.state.active = 0;
    }

    fn engage(&mut self) {
        if self.state.testing {
            return;
        }
        self.state.flying = true;
        self.state.pitch_deg = 0.0;
        self.state.held_m = self.state.seen.as_ref().map_or(0.0, |s| s.altitude_m);
    }

    fn look(&mut self, readings: &Readings<'_>) -> Seen {
        let receiver = readings.receivers.first();
        let satellites = receiver.map_or(&[][..], |set| set.satellites);
        let satellites_in_view = satellites.len();
        let satellites_sought = satellites
            .iter()
            .filter(|sat| sat.cn0_db_hz.is_none())
            .count();
        let fix = receiver.and_then(|set| set.fix);
        let last = self.state.seen.as_ref();
        let attitude = readings.attitudes.first().copied().flatten().unwrap();
        let nose = attitude.value.body_to_level * DVec3::X;
        let air = readings.air.first().copied().flatten().map(|air| air.value);
        let (altitude_m, climb_m_s, ground_m, place, heading_deg) = match fix {
            Some(fix) => {
                let place = fix.position;
                let east_rad = sim_indicate::magnetic_variation_rad(place).unwrap_or(0.0);
                let altitude_m =
                    place.height_m - sim_geo::egm96_undulation_m(place.lat_rad, place.lon_rad);
                let ground_m = self.ground.height_msl_m(&place);
                let heading_deg = (nose.y.atan2(nose.x) + east_rad)
                    .to_degrees()
                    .rem_euclid(360.0);
                (
                    altitude_m,
                    -fix.velocity_ned_m_s.z,
                    ground_m,
                    Some(place),
                    heading_deg,
                )
            }
            None => (
                last.map_or(0.0, |s| s.altitude_m),
                last.map_or(0.0, |s| s.climb_m_s),
                None,
                None,
                nose.y.atan2(nose.x).to_degrees().rem_euclid(360.0),
            ),
        };
        let station = self
            .receiver
            .listen(TUNED_KHZ, &readings.antenna, readings.around)
            .unwrap();
        let surface = self.shelf.surface.borrow();
        let surface_free = surface.as_ref().is_none_or(WorldSurfaceHandle::is_free);
        let state = &mut self.state;
        if state.follows_route
            && let (Some(place), Some(to)) = (place.as_ref(), state.route.get(state.active))
        {
            let (bearing_deg, away_m) = toward(place, to);
            state.selected_deg = bearing_deg;
            if away_m < REACHED_M && state.active + 1 < state.route.len() {
                state.active += 1;
            }
        }
        Seen {
            heading_deg,
            altitude_m,
            climb_m_s,
            airspeed_m_s: air
                .and_then(|air| air.impact_pa)
                .map(cas_from_impact_pressure_m_s),
            temperature_k: air.and_then(|air| air.temperature_k),
            above_ground_m: ground_m.map(|ground_m| altitude_m - ground_m),
            traffic: readings
                .traffic
                .iter()
                .map(|other| (other.ident.clone(), other.age_s))
                .collect(),
            servos_ready: [readings.servos.roll, readings.servos.pitch]
                .iter()
                .all(|servo| servo.is_some_and(|servo| servo.ready)),
            station,
            runway: readings.antenna.runway,
            surface_free,
            fix_present: fix.is_some(),
            satellites_in_view,
            satellites_sought,
        }
    }

    fn autopilot(&mut self, seen: &Seen) -> ServoDemand {
        let state = &mut self.state;
        if !state.flying || state.gyro_failed {
            return ServoDemand::default();
        }
        let off_deg = turn_deg(seen.heading_deg, state.selected_deg);
        let climb_m_s = ((state.held_m - seen.altitude_m) * 0.1).clamp(-2.0, 2.0);
        let off_m_s = climb_m_s - seen.climb_m_s;
        state.pitch_deg = (state.pitch_deg + 0.4 * off_m_s / STEP_HZ as f64).clamp(-8.0, 8.0);
        let clutched = |attitude_deg| {
            Some(AxisDemand {
                attitude_deg,
                share: 1.0,
            })
        };
        ServoDemand {
            roll: clutched((off_deg * 1.2).clamp(-20.0, 20.0)),
            pitch: clutched((state.pitch_deg + off_m_s).clamp(-8.0, 8.0)),
            auto_trim: true,
            ..ServoDemand::default()
        }
    }
}

/// The turn from one heading to another, degrees, right positive.
pub(crate) fn turn_deg(from_deg: f64, to_deg: f64) -> f64 {
    (to_deg - from_deg + 180.0).rem_euclid(360.0) - 180.0
}

/// Bearing in degrees and distance in metres from `place` to a point nearby.
fn toward(place: &Geodetic, to: &RoutePoint) -> (f64, f64) {
    let north_m = (to.latitude_deg - place.lat_rad.to_degrees()) * EARTH_M_PER_DEG;
    let east_m =
        (to.longitude_deg - place.lon_rad.to_degrees()) * EARTH_M_PER_DEG * place.lat_rad.cos();
    (
        east_m.atan2(north_m).to_degrees().rem_euclid(360.0),
        north_m.hypot(east_m),
    )
}

impl InstalledAvionics for TwoAxis {
    fn period(&self) -> TickSpan {
        TickSpan::from_ticks(TICKS_PER_SECOND / STEP_HZ)
    }

    fn step(&mut self, readings: &Readings<'_>) -> ServoDemand {
        let seen = self.look(readings);
        let asked = self.autopilot(&seen);
        self.state.steps += 1;
        if !readings.signals.is_empty() {
            self.state.controls.push(readings.signals.to_vec());
        }
        self.state.seen = Some(seen);
        asked
    }

    fn copy(&self) -> Box<dyn InstalledAvionics> {
        Box::new(self.clone())
    }

    fn switch_off(&mut self) {
        self.shelf.route.borrow_mut().clone_from(&self.state.route);
        let off = format!("{} off", self.state.registration);
        self.shelf.log.borrow_mut().push(off);
    }

    fn route(&self) -> Option<Vec<RoutePoint>> {
        self.state.has_routes.then(|| self.state.route.clone())
    }

    fn offer_route(&mut self, points: &[RoutePoint]) {
        self.state.offered = points.to_vec();
        if !points.is_empty() && !self.state.asks_first {
            self.accept_route();
        }
    }

    fn active_point(&self) -> Option<usize> {
        (!self.state.route.is_empty()).then_some(self.state.active)
    }

    fn take_autopilot(&mut self) -> bool {
        self.state.handed_over = self.state.handed_over.wrapping_add(1);
        if self.state.seen.is_none() {
            return false;
        }
        self.engage();
        self.state.follows_route = self.state.flying;
        self.state.flying
    }

    fn press(&mut self, key: PanelKey) {
        self.state.keys.push(key);
        match key {
            PanelKey::Autopilot if self.state.flying => self.state.flying = false,
            PanelKey::Autopilot => self.engage(),
            PanelKey::HeadingLeft => self.hold(self.state.selected_deg - KEY_TURN_DEG),
            PanelKey::HeadingRight => self.hold(self.state.selected_deg + KEY_TURN_DEG),
            _ => {}
        }
    }

    fn hold_talk_key(&mut self, held: bool) {
        self.state.talking = held;
    }

    fn faults(&self) -> Vec<Fault> {
        vec![Fault {
            id: GYRO.into(),
            name: "Autopilot gyro".into(),
            active: self.state.gyro_failed,
        }]
    }

    fn switch_fault(&mut self, id: &str, active: bool) -> bool {
        let known = id == GYRO;
        if known {
            self.state.gyro_failed = active;
        }
        known
    }
}
