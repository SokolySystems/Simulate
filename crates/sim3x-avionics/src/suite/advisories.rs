//! Messages about the flight: the next turn, the arrival, the descent and the tanks.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use libm::{atan, tan};
use serde::{Deserialize, Serialize};

use crate::earth::wrap_180;
use crate::sensed::GpsFix;

use super::alerts::Alerts;
use super::fms::Fms;
use super::messages::{Cause, Notice};
use super::selections::compass;
use super::settings::{AlarmSetup, NextWaypointAlarm};
use super::vnav::{Vnav, VnavEvent};

/// Bank a turn may need before it is called steep, degrees.
const STEEP_BANK_DEG: f64 = 25.0;
/// The descent has begun once the aircraft is no further below the path than this, feet.
const BEGUN_FT: f64 = 10.0;

/// The turn that has been announced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Turn {
    /// The waypoint it is at.
    ident: String,
    text: String,
    steep: bool,
}

/// What has been told already, and what of it still holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Advisories {
    turn: Option<Turn>,
    /// The destination that is near.
    arrival: Option<String>,
    /// The descent is about to begin.
    descent: bool,
    /// Its end is near.
    target: bool,
}

/// What the advisories are judged from.
pub(super) struct Progress<'a> {
    pub(super) fix: Option<&'a GpsFix>,
    pub(super) fms: &'a Fms,
    pub(super) variation_deg: f64,
    /// The tanks are to be changed now.
    pub(super) tanks_due: bool,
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
        if progress.tanks_due {
            alerts.tell(Notice::SwitchTanks.text(), progress.uptime_s);
        }
        let flown = progress.fix.filter(|_| progress.flying);
        self.turn = flown.and_then(|fix| self.next_turn(progress, fix, alarms));
        self.arrival = flown.and_then(|_| arrival(progress, alarms));
    }

    /// Follows the vertical profile and what just happened on it.
    pub(super) fn follow_descent(&mut self, vnav: &Vnav, event: Option<VnavEvent>) {
        match event {
            Some(VnavEvent::Approaching) => self.descent = true,
            Some(VnavEvent::NearTarget) => self.target = true,
            None => {}
        }
        let above_ft = vnav.path.and_then(|path| path.above_ft);
        self.descent &= above_ft.is_some_and(|above| above < -BEGUN_FT) && !self.target;
        self.target &= above_ft.is_some();
    }

    /// What holds a message now.
    pub(super) fn causes(&self) -> Vec<Cause> {
        let mut causes = Vec::new();
        if let Some(turn) = &self.turn {
            causes.push(Cause::new(turn.text.clone()));
            if turn.steep {
                causes.push(Notice::SteepTurn.into());
            }
        }
        if let Some(ident) = &self.arrival {
            causes.push(Cause::new(format!("Arriving at {ident}")));
        }
        if self.descent {
            causes.push(Notice::ApproachingProfile.into());
        }
        if self.target {
            causes.push(Notice::ApproachingTarget.into());
        }
        causes
    }

    /// The turn at the next waypoint, once it is due and until it is flown.
    fn next_turn(
        &self,
        progress: &Progress<'_>,
        fix: &GpsFix,
        alarms: &AlarmSetup,
    ) -> Option<Turn> {
        let guidance = progress.fms.guidance?;
        let [now, next, ..] = progress.fms.ahead() else {
            return None;
        };
        let ident = &now.point.ident;
        let due = match alarms.next_waypoint {
            NextWaypointAlarm::Off => return None,
            NextWaypointAlarm::Distance(nm) => guidance.distance_nm <= nm,
            NextWaypointAlarm::Time(s) => guidance.ete_s.is_some_and(|ete| ete <= f64::from(s)),
        };
        // Announced once, it holds until the turn is over, however the speed changes.
        if let Some(told) = self.turn.as_ref().filter(|told| told.ident == *ident) {
            return Some(told.clone());
        }
        if !due {
            return None;
        }
        let course = now.point.at.course_deg(next.point.at);
        let magnetic = compass(course - progress.variation_deg);
        // The bank that turns in no more room than the leg leaves.
        let turn = wrap_180(course - guidance.course_deg).abs().min(150.0);
        let length = now.point.at.distance_nm(next.point.at);
        let radius = length / tan((turn / 2.0).to_radians()).max(0.05);
        let speed = fix.ground_speed_kt;
        let bank = atan(speed * speed / (68_625.0 * radius.max(0.05)));
        Some(Turn {
            ident: ident.clone(),
            text: format!("Next DTK {magnetic:03.0}°"),
            steep: bank.to_degrees() > STEEP_BANK_DEG,
        })
    }
}

/// The destination, while the aircraft in the air is near it.
fn arrival(progress: &Progress<'_>, alarms: &AlarmSetup) -> Option<String> {
    let within = alarms.arrival_nm?;
    let guidance = progress.fms.guidance?;
    // The active leg is the one the flight ends with, or leads to a point by itself.
    if progress.fms.landing().is_some_and(|last| last > 0) {
        return None;
    }
    let last = &progress.fms.leg.as_ref()?.to.point.ident;
    (guidance.distance_nm <= within).then(|| last.clone())
}
