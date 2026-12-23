//! The avionics: everything the displays show, and everything their pilots have set.
//!
//! One suite runs beside the sensors. A display draws from a copy of it and sends back
//! commands, so any number of displays agree.

use alloc::vec;
use alloc::vec::Vec;

pub mod advisories;
pub mod afcs;
pub mod alerts;
mod commands;
pub mod engine;
pub mod flight;
pub mod fms;
pub mod glide;
pub mod hazards;
pub mod load;
pub mod log_row;
pub mod logs;
pub mod memory;
pub mod messages;
pub mod nav;
pub mod proximity;
pub mod radios;
pub mod receiver;
pub mod safe;
pub mod selections;
pub mod settings;
mod status;
pub mod tanks;
pub mod timers;
pub mod vnav;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::aircraft::Aircraft;
use crate::navdata::{NavDb, NavPoint, PointKind};
use crate::sensed::Sensed;

use advisories::{Advisories, Progress};
use afcs::{Afcs, Situation};
use alerts::{Alerts, Sound};
use engine::EngineMonitor;
use flight::FlightData;
use fms::Fms;
use glide::{Glide, Start};
use hazards::{Hazards, Surroundings};
use load::Load;
use logs::Logs;
use messages::Installed;
use nav::{Airports, Nav};
use proximity::Proximity;
use radios::Radios;
use receiver::Receiver;
use safe::SafeAltitudes;
use selections::Selections;
use settings::Settings;
pub use status::{AhrsInput, Reversion, Status};
use tanks::TankTimer;
use timers::{Motion, Timers};
use vnav::{Vnav, VnavEvent};

/// Seconds between two looks at the database for the airports around.
const AROUND_EVERY_S: f64 = 5.0;

/// Longest step the laws and the timers are run over, seconds. More time than this between
/// two steps is an interruption, not a flight.
const LONGEST_STEP_S: f64 = 1.0;

/// The avionics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suite {
    /// The aircraft it is configured for.
    pub aircraft: Aircraft,
    /// What the sensors gave last, with the standby's data where it stands in.
    pub sensed: Sensed,
    /// Quantities worked out from it.
    pub flight: FlightData,
    /// The pilot's selections.
    pub selections: Selections,
    /// The radios.
    pub radios: Radios,
    /// The navigation source.
    pub nav: Nav,
    /// The flight plan and its guidance.
    pub fms: Fms,
    /// Vertical navigation.
    pub vnav: Vnav,
    /// The flight director and autopilot.
    pub afcs: Afcs,
    /// The engine monitor.
    pub engine: EngineMonitor,
    /// Alerts, messages and sounds.
    pub alerts: Alerts,
    /// Terrain, obstacles and traffic.
    pub hazards: Hazards,
    /// The timers.
    pub timers: Timers,
    /// The reminder to change tanks.
    pub tanks: TankTimer,
    /// The logs of flights and tracks.
    pub logs: Logs,
    /// The waypoints the pilot is warned of coming near.
    pub proximity: Proximity,
    /// The display's own satellite receiver.
    pub receiver: Receiver,
    /// What the pilot has set up.
    pub settings: Settings,
    /// The load.
    pub load: Load,
    /// The ticked items of each checklist.
    pub checked: Vec<Vec<bool>>,
    /// The nearest airport.
    pub nearest_airport: Option<NavPoint>,
    /// The glide.
    pub glide: Glide,
    /// Altitudes that clear the ground.
    pub safe: SafeAltitudes,
    /// The health of the sensors.
    pub status: Status,
    advisories: Advisories,
    installed: Installed,
    since_around_s: f64,
}

impl Suite {
    /// The avionics of `aircraft` as power is applied.
    #[must_use]
    pub fn new(aircraft: Aircraft) -> Self {
        Self {
            sensed: Sensed::default(),
            flight: FlightData::default(),
            selections: Selections::default(),
            radios: Radios::new(&aircraft.registration),
            nav: Nav::default(),
            fms: Fms::default(),
            vnav: Vnav::default(),
            afcs: Afcs::default(),
            engine: EngineMonitor::default(),
            alerts: Alerts::default(),
            hazards: Hazards::default(),
            timers: Timers::default(),
            tanks: TankTimer::default(),
            logs: Logs::default(),
            proximity: Proximity::default(),
            receiver: Receiver::default(),
            settings: Settings::default(),
            load: Load::new(&aircraft.mass),
            checked: aircraft
                .checklists
                .iter()
                .map(|list| vec![false; list.items.len()])
                .collect(),
            nearest_airport: None,
            glide: Glide::default(),
            safe: SafeAltitudes::default(),
            status: Status::default(),
            advisories: Advisories::default(),
            installed: Installed::default(),
            since_around_s: AROUND_EVERY_S,
            aircraft,
        }
    }

    /// Takes new sensor data `dt_s` after the last and works everything out again.
    pub fn step(&mut self, sensed: Sensed, dt_s: f64, db: &dyn NavDb) {
        let dt_s = if dt_s.is_finite() {
            dt_s.clamp(0.0, LONGEST_STEP_S)
        } else {
            0.0
        };
        self.sensed = sensed;
        self.sensed.discard_invalid();
        self.receiver.step(&self.sensed);
        self.status.stand_in(&mut self.sensed);
        self.look_around(dt_s, db);
        self.flight
            .step(&self.sensed, self.selections.baro_inhg, dt_s);
        self.radios.step(&mut self.sensed, dt_s);
        self.navigate();
        self.fly(dt_s);
        self.engine.step(
            &self.sensed.engine,
            &self.aircraft.engine,
            self.timers.flying,
            dt_s,
        );
        self.keep_time(dt_s);
        self.watch(dt_s, db);
    }

    /// What the database has about the place the aircraft is at.
    fn look_around(&mut self, dt_s: f64, db: &dyn NavDb) {
        self.since_around_s += dt_s;
        let due = self.since_around_s >= AROUND_EVERY_S;
        if due {
            self.since_around_s = 0.0;
            self.installed = Installed::look(&self.fms, db);
        }
        let Some(fix) = self.sensed.gps else {
            self.flight.above_ground_ft = None;
            return;
        };
        self.flight.above_ground_ft = db
            .terrain_ft(fix.at)
            .map(|ground| (fix.altitude_ft - ground).max(0.0));
        if !due {
            return;
        }
        self.flight.variation_deg = db.variation_deg(fix.at);
        self.nearest_airport = db.nearest(PointKind::Airport, fix.at, 1).into_iter().next();
        let start = Start {
            at: fix.at,
            altitude_ft: fix.altitude_ft,
            track_deg: fix.track_deg,
            wind: self.flight.wind,
        };
        self.glide = Glide::from(start, &self.aircraft, db);
        let leg_end = self.fms.leg.as_ref().map(|leg| leg.to.point.at);
        self.safe = SafeAltitudes::from(fix.at, leg_end, db);
    }

    fn navigate(&mut self) {
        let fix = self.sensed.gps;
        let variation = self.flight.variation_deg;
        self.fms.step(fix.as_ref(), variation);
        let speed = fix.map(|fix| fix.ground_speed_kt);
        let event = self.vnav.step(&self.fms, speed, self.flight.altitude_ft);
        let event = event.filter(|_| self.vnav.messages);
        self.advisories.follow_descent(&self.vnav, event);
        if event == Some(VnavEvent::Approaching) {
            self.alerts.play(Sound::VerticalTrack);
        }
        let airports = Airports {
            nearest: self.nearest_airport.as_ref(),
            best: self.glide.best.as_ref(),
        };
        self.nav.step(
            &self.sensed,
            &self.fms,
            &mut self.selections,
            variation,
            airports,
        );
    }

    /// What the flight director reads.
    fn situation(&self) -> Situation<'_> {
        Situation {
            sensed: &self.sensed,
            altitude_ft: self.flight.altitude_ft,
            tas_kt: self.flight.tas_kt,
            track_deg: self.flight.track_deg,
            accel_kt_s: self.flight.accel_kt_s,
            above_ground_ft: self.flight.above_ground_ft,
            variation_deg: self.flight.variation_deg,
            selected_ft: self.selections.altitude_ft,
            nav: &self.nav,
            fms: &self.fms,
            vnav: &self.vnav,
            limits: &self.aircraft.autopilot,
        }
    }

    fn fly(&mut self, dt_s: f64) {
        let mut afcs = self.afcs.clone();
        let mut selections = self.selections;
        afcs.step(&self.situation(), &mut selections, dt_s);
        self.selections = selections;
        if afcs.engaged && !self.afcs.engaged {
            self.alerts.play(Sound::EngagingAutopilot);
        }
        self.go_on_with(afcs);
    }

    /// Takes the director as it now is, and tells aloud what has let go of the controls.
    fn go_on_with(&mut self, afcs: Afcs) {
        if afcs.disconnect.is_some() && self.afcs.disconnect.is_none() {
            self.alerts.play(Sound::Disconnect);
        }
        if afcs.yaw_disconnect.is_some() && self.afcs.yaw_disconnect.is_none() {
            self.alerts.play(Sound::YawDamper);
        }
        self.afcs = afcs;
    }

    fn keep_time(&mut self, dt_s: f64) {
        let speed = self
            .sensed
            .gps
            .map(|fix| fix.ground_speed_kt)
            .or(self.sensed.air.map(|air| air.ias_kt));
        let speed_kt = speed.unwrap_or(0.0);
        let motion = Motion {
            speed_kt,
            on_ground: self.sensed.on_ground,
        };
        self.timers.step(motion, dt_s);
        // Without a tachometer the flight itself tells that the engine runs.
        let rpm = self.sensed.engine.rpm;
        let progress = logs::Progress {
            at: self.sensed.gps.map(|fix| fix.at),
            speed_kt,
            track_deg: self.sensed.gps.map_or(0.0, |fix| fix.track_deg),
            utc_s: self.sensed.utc_s,
            airport: self.nearest_airport.as_ref().map(|a| a.ident.as_str()),
            engine_runs: rpm.map_or(self.timers.flying, |rpm| rpm > engine::RUNNING_RPM),
            flying: self.timers.flying,
        };
        self.logs.step(&progress, &self.settings.track, dt_s);
        self.proximity.follow(&self.fms.user_points);
    }

    fn watch(&mut self, dt_s: f64, db: &dyn NavDb) {
        let sounds = self.settings.sound;
        let altitude = self.flight.altitude_ft;
        let vs_fpm = self.sensed.air.map_or(0.0, |air| air.vs_fpm);
        self.alerts
            .watch_altitude(altitude, self.selections.altitude_ft, sounds.altitude, dt_s);
        self.alerts.watch_minimums(
            altitude,
            self.selections.minimums_ft,
            vs_fpm < 0.0,
            sounds.minimums,
        );
        let around = Surroundings {
            fix: self.sensed.gps.as_ref(),
            altitude_ft: altitude,
            pressure_altitude_ft: self.sensed.air.map(|air| air.pressure_alt_ft),
            vs_fpm,
            above_ground_ft: self.flight.above_ground_ft,
            on_ground: self.sensed.on_ground,
            traffic: self.sensed.traffic.as_deref(),
            service: self.sensed.traffic_service(),
            airport: self.nearest_airport.as_ref(),
            destination: hazards::destination(&self.fms),
        };
        self.hazards
            .step(&around, &self.settings, db, &mut self.alerts, dt_s);
        let used_gal = self.engine.flow_gph(&self.sensed.engine).unwrap_or(0.0) * dt_s / 3_600.0;
        let progress = Progress {
            fix: self.sensed.gps.as_ref(),
            fms: &self.fms,
            variation_deg: self.flight.variation_deg,
            tanks_due: self
                .tanks
                .step(self.timers.flying, (dt_s, used_gal), &self.settings.alarms),
            flying: self.timers.flying,
            uptime_s: self.sensed.uptime_s,
        };
        self.advisories
            .step(&progress, &self.settings.alarms, &mut self.alerts);
        let causes = self.status.causes(
            &self.sensed,
            &self.aircraft.engine,
            self.afcs.protection.enabled,
        );
        self.alerts.hold(&causes);
        let messages = self.message_causes();
        self.alerts
            .hold_messages(&messages, self.sensed.uptime_s, dt_s);
    }
}
