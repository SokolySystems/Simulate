//! Messages about the flight: the next turn, the arrival, stored waypoints and the tanks.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use libm::{atan, floor, tan};
use serde::{Deserialize, Serialize};

use crate::earth::wrap_180;
use crate::sensed::GpsFix;

use super::alerts::Alerts;
use super::fms::Fms;
use super::selections::compass;
use super::settings::{AlarmSetup, NextWaypointAlarm};

/// Seconds before the turn its alarm comes.
const TURN_NOTICE_S: f64 = 15.0;
/// A stored waypoint is announced this near, nautical miles.
const PROXIMITY_NM: f64 = 1.0;
/// Bank a turn may need before it is called steep, degrees.
const STEEP_BANK_DEG: f64 = 25.0;

/// What has been told already.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Advisories {
    turn_told: Option<String>,
    arrival_told: Option<String>,
    near_told: Vec<String>,
    tank_told: u32,
    had_position: bool,
}

/// What the advisories are judged from.
pub(super) struct Progress<'a> {
    pub(super) fix: Option<&'a GpsFix>,
    pub(super) fms: &'a Fms,
    pub(super) variation_deg: f64,
    pub(super) tank_s: f64,
    pub(super) flying: bool,
    pub(super) uptime_s: f64,
}

impl Advisories {
    pub(super) fn step(
        &mut self,
        progress: &Progress<'_>,
        alarms: &AlarmSetup,
        alerts: &mut Alerts,
    ) {
        let now = progress.uptime_s;
        let Some(fix) = progress.fix else {
            if self.had_position {
                alerts.tell("Lost Satellite Reception", now);
            }
            self.had_position = false;
            return;
        };
        self.had_position = true;
        if progress.flying {
            self.next_turn(progress, fix, alarms, alerts);
            self.arrival(progress, alarms, alerts);
            self.tanks(progress, alarms, alerts);
        }
        if alarms.proximity {
            self.proximity(progress, fix, alerts);
        }
    }

    fn next_turn(
        &mut self,
        progress: &Progress<'_>,
        fix: &GpsFix,
        alarms: &AlarmSetup,
        alerts: &mut Alerts,
    ) {
        let (Some(guidance), [now, next, ..]) = (progress.fms.guidance, progress.fms.ahead())
        else {
            return;
        };
        let due = match alarms.next_waypoint {
            NextWaypointAlarm::Off => false,
            NextWaypointAlarm::Distance(nm) => guidance.distance_nm <= nm,
            NextWaypointAlarm::Time(s) => guidance.ete_s.is_some_and(|ete| ete <= s),
            NextWaypointAlarm::Turn => {
                let lead = fix.ground_speed_kt * TURN_NOTICE_S / 3_600.0;
                guidance.distance_nm <= lead + 0.3
            }
        };
        let ident = &now.point.ident;
        if !due || self.turn_told.as_ref() == Some(ident) {
            return;
        }
        self.turn_told = Some(ident.clone());
        let course = now.point.at.course_deg(next.point.at);
        let magnetic = compass(course - progress.variation_deg);
        alerts.tell(format!("Next DTK {magnetic:03.0}°"), progress.uptime_s);
        // The bank that turns in no more room than the leg leaves.
        let turn = wrap_180(course - guidance.course_deg).abs().min(150.0);
        let length = now.point.at.distance_nm(next.point.at);
        let radius = length / tan((turn / 2.0).to_radians()).max(0.05);
        let speed = fix.ground_speed_kt;
        let bank = atan(speed * speed / (68_625.0 * radius.max(0.05)));
        if bank.to_degrees() > STEEP_BANK_DEG {
            alerts.tell("Steep Turn Ahead", progress.uptime_s);
        }
    }

    fn arrival(&mut self, progress: &Progress<'_>, alarms: &AlarmSetup, alerts: &mut Alerts) {
        let (Some(within), Some(guidance)) = (alarms.arrival_nm, progress.fms.guidance) else {
            return;
        };
        let ahead = progress.fms.ahead();
        let last = match (ahead, &progress.fms.leg) {
            ([only], _) => &only.point.ident,
            ([], Some(leg)) => &leg.to.point.ident,
            _ => return,
        };
        if guidance.distance_nm <= within && self.arrival_told.as_ref() != Some(last) {
            self.arrival_told = Some(last.clone());
            alerts.tell(format!("Arriving at {last}"), progress.uptime_s);
        }
    }

    fn tanks(&mut self, progress: &Progress<'_>, alarms: &AlarmSetup, alerts: &mut Alerts) {
        let Some(every_min) = alarms.fuel_tank_min.filter(|minutes| *minutes > 0) else {
            return;
        };
        let due = floor(progress.tank_s / (f64::from(every_min) * 60.0)) as u32;
        if due > self.tank_told {
            alerts.tell("Switch Fuel Tanks", progress.uptime_s);
        }
        self.tank_told = due;
    }

    fn proximity(&mut self, progress: &Progress<'_>, fix: &GpsFix, alerts: &mut Alerts) {
        let near: Vec<String> = progress
            .fms
            .user_points
            .iter()
            .filter(|point| point.at.distance_nm(fix.at) <= PROXIMITY_NM)
            .map(|point| point.ident.clone())
            .collect();
        for ident in &near {
            if !self.near_told.contains(ident) {
                alerts.tell(format!("Proximity Alarm {ident}"), progress.uptime_s);
            }
        }
        self.near_told = near;
    }
}
