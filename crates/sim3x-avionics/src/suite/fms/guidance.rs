//! Guidance along the active leg, and the change from one leg to the next.

use alloc::string::String;
use alloc::vec::Vec;
use libm::{pow, tan};
use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_180, wrap_360};
use crate::navdata::{ApproachGuidance, FixRole, PointKind};
use crate::sensed::GpsFix;

use super::{ActiveLeg, Fms, LegKind};

/// Bank a turn from one leg to the next is planned at, degrees.
const TURN_BANK_DEG: f64 = 20.0;
/// Gravity, nautical miles per hour squared, for turn radii in nautical miles.
const GRAVITY_NM_PER_H2: f64 = 68_624.0;
/// Farthest ahead of a point a turn starts, nautical miles.
const MAX_LEAD_NM: f64 = 5.0;
/// Within this distance of an airport of the plan the terminal scale applies.
const TERMINAL_NM: f64 = 30.0;
/// Within this distance of the final approach fix the approach scale applies.
const APPROACH_NM: f64 = 2.0;
/// Slowest ground speed a time is worked out at, knots.
const MIN_GROUND_SPEED_KT: f64 = 15.0;

/// The phase of flight, which sets the deviation scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FlightPhase {
    /// Between terminal areas.
    #[default]
    Enroute,
    /// Within 30 nautical miles of an airport of the plan.
    Terminal,
    /// On an approach leg.
    Approach,
}

impl FlightPhase {
    /// Full-scale deviation, nautical miles.
    #[must_use]
    pub const fn full_scale_nm(self) -> f64 {
        match self {
            Self::Enroute => 5.0,
            Self::Terminal => 1.25,
            Self::Approach => 0.25,
        }
    }
}

/// The pilot's choice of deviation scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CdiScale {
    /// The phase of flight sets it.
    #[default]
    Auto,
    /// The scale of one phase, held.
    Fixed(FlightPhase),
}

/// When a leg gives way to the next.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Transition {
    /// Early enough to turn onto the next leg.
    #[default]
    Auto,
    /// Within this distance of the point, nautical miles.
    Distance(f64),
}

/// Guidance along the active leg.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GpsGuidance {
    /// True course of the leg where the aircraft is, degrees.
    pub course_deg: f64,
    /// Distance right of the leg, nautical miles.
    pub across_nm: f64,
    /// Distance to the point the leg ends at, nautical miles.
    pub distance_nm: f64,
    /// True bearing of that point, degrees.
    pub bearing_deg: f64,
    /// Time to it, seconds, at the present ground speed.
    pub ete_s: Option<f64>,
    /// The point lies ahead.
    pub to: bool,
    /// The phase of flight.
    pub phase: FlightPhase,
    /// Full-scale deviation, nautical miles.
    pub full_scale_nm: f64,
}

/// True course of the leg at the place abeam of `here`: a great circle changes its
/// course along the way.
fn course_abeam(leg: &ActiveLeg, here: LatLon) -> f64 {
    let start_course = leg.from.course_deg(leg.to.point.at);
    let along = here.about(leg.from, start_course).along_nm.max(0.0);
    let abeam = leg.from.moved(start_course, along);
    let passed = along >= leg.from.distance_nm(leg.to.point.at);
    if passed || abeam.distance_nm(leg.to.point.at) < 0.05 {
        wrap_360(leg.to.point.at.course_deg(leg.from) + 180.0)
    } else {
        abeam.course_deg(leg.to.point.at)
    }
}

impl Fms {
    /// Follows the aircraft along the plan. Returns the points passed.
    pub(in crate::suite) fn step(&mut self, fix: Option<&GpsFix>, variation: f64) -> Vec<String> {
        let Some(fix) = fix else {
            self.guidance = None;
            self.glidepath = None;
            self.downgraded = false;
            return Vec::new();
        };
        let mut passed = Vec::new();
        // One leg can be shorter than the turn onto it, so several may pass in a step.
        for _ in 0..self.plan.points.len().max(1) {
            self.guidance = self.along(fix, variation);
            let Some(ident) = self.sequence(fix) else {
                break;
            };
            passed.push(ident);
        }
        self.downgraded = self.has_glidepath() && !fix.augmented;
        self.glidepath = self.vertical(fix);
        passed
    }

    fn along(&mut self, fix: &GpsFix, variation: f64) -> Option<GpsGuidance> {
        let leg = self.leg.as_ref()?;
        let to = leg.to.point.at;
        let distance = fix.at.distance_nm(to);
        let bearing = fix.at.course_deg(to);
        let (course, across) = if let Some(obs) = self.obs_deg {
            let course = wrap_360(obs + variation);
            (course, fix.at.about(to, course).across_nm)
        } else if leg.from.distance_nm(to) < 0.01 {
            (bearing, 0.0)
        } else {
            let course = course_abeam(leg, fix.at);
            let start = leg.from.course_deg(to);
            (course, fix.at.about(leg.from, start).across_nm)
        };
        let phase = self.phase(fix.at);
        // A scale set by hand gives way to the automatic one once the two agree.
        if self.scale == CdiScale::Fixed(phase) {
            self.scale = CdiScale::Auto;
        }
        let scale = match self.scale {
            CdiScale::Auto => phase,
            CdiScale::Fixed(held) => held,
        };
        let speed = fix.ground_speed_kt;
        Some(GpsGuidance {
            course_deg: course,
            across_nm: across,
            distance_nm: distance,
            bearing_deg: bearing,
            ete_s: (speed > MIN_GROUND_SPEED_KT).then(|| distance / speed * 3_600.0),
            to: wrap_180(bearing - course).abs() <= 90.0,
            phase,
            full_scale_nm: scale.full_scale_nm(),
        })
    }

    fn phase(&self, here: LatLon) -> FlightPhase {
        let Some(leg) = &self.leg else {
            return FlightPhase::Enroute;
        };
        let near_final = self
            .plan
            .points
            .iter()
            .any(|p| p.role == FixRole::Final && here.distance_nm(p.point.at) < APPROACH_NM);
        let on_final = matches!(leg.to.role, FixRole::MissedApproachPoint)
            || (leg.to.role == FixRole::Final && near_final);
        if on_final {
            return FlightPhase::Approach;
        }
        let points = self.plan.points.iter().chain(core::iter::once(&leg.to));
        let runway = self.final_path.map(|path| path.threshold);
        let airport_near = points
            .map(|p| &p.point)
            .chain(self.plan.destination())
            .filter(|point| point.kind == PointKind::Airport)
            .map(|point| point.at)
            .chain(runway)
            .any(|at| here.distance_nm(at) <= TERMINAL_NM);
        let in_procedure = leg.to.role != FixRole::Enroute;
        if airport_near || in_procedure {
            FlightPhase::Terminal
        } else {
            FlightPhase::Enroute
        }
    }

    /// The course of the leg after the active one, true degrees.
    fn next_course(&self) -> Option<f64> {
        let index = self.active_index()?;
        let (here, next) = (
            self.plan.points.get(index)?,
            self.plan.points.get(index + 1)?,
        );
        Some(here.point.at.course_deg(next.point.at))
    }

    /// Starts the next leg when it is time to. Returns the point left behind.
    fn sequence(&mut self, fix: &GpsFix) -> Option<String> {
        let guidance = self.guidance?;
        if self.obs_deg.is_some() || self.suspended {
            return None;
        }
        let leg = self.leg.as_ref()?;
        let holds_at_point = leg.to.role == FixRole::MissedApproachPoint;
        let lead = match self.transition {
            _ if holds_at_point => 0.0,
            Transition::Distance(nm) => nm,
            Transition::Auto => self.next_course().map_or(0.0, |next| {
                turn_lead_nm(fix.ground_speed_kt, wrap_180(next - guidance.course_deg))
            }),
        };
        let reached = !guidance.to || guidance.distance_nm <= lead.max(0.02);
        // Far off the course line the point has not been flown over, only drawn level.
        let near = guidance.distance_nm <= lead.max(guidance.full_scale_nm * 2.0).max(1.0);
        if !reached || !near {
            return None;
        }
        if holds_at_point {
            self.suspended = true;
            return None;
        }
        let ident = leg.to.point.ident.clone();
        let next = match leg.kind {
            LegKind::Plan(index) | LegKind::DirectToPlan(index) | LegKind::Vectors(index) => {
                index + 1
            }
            LegKind::DirectTo => return None,
        };
        if next >= self.plan.points.len() {
            return None;
        }
        self.fly_leg(next, Some(fix.at));
        Some(ident)
    }

    /// Distances and times to every point from the active one on, nautical miles and
    /// seconds: along the leg to the first, and along the plan from there.
    #[must_use]
    pub fn cumulative(&self, ground_speed_kt: f64) -> Vec<(f64, Option<f64>)> {
        let Some(guidance) = self.guidance else {
            return Vec::new();
        };
        let mut sum = guidance.distance_nm;
        let mut before: Option<LatLon> = None;
        self.ahead()
            .iter()
            .map(|p| {
                if let Some(at) = before {
                    sum += at.distance_nm(p.point.at);
                }
                before = Some(p.point.at);
                let time = (ground_speed_kt > MIN_GROUND_SPEED_KT)
                    .then(|| sum / ground_speed_kt * 3_600.0);
                (sum, time)
            })
            .collect()
    }

    /// The annunciation of the phase or approach guidance under the course needle.
    #[must_use]
    pub fn phase_label(&self) -> &'static str {
        if self.suspended {
            return "SUSP";
        }
        if self.obs_deg.is_some() {
            return "OBS";
        }
        self.phase_name()
    }

    /// The phase of flight or the approach guidance itself, whatever holds the sequence.
    #[must_use]
    pub fn phase_name(&self) -> &'static str {
        match (self.guidance.map(|g| g.phase), self.approach_guidance()) {
            (Some(FlightPhase::Approach), Some(_)) if self.downgraded => "LNAV",
            (Some(FlightPhase::Approach), Some(guidance)) => match guidance {
                ApproachGuidance::Lpv => "LPV",
                ApproachGuidance::LnavVnav => "L/VNAV",
                ApproachGuidance::LnavPlusV => "LNAV+V",
                ApproachGuidance::Lnav => "LNAV",
                _ => "APR",
            },
            (Some(FlightPhase::Approach), None) => "APR",
            (Some(FlightPhase::Terminal), _) => "TERM",
            (Some(FlightPhase::Enroute), _) => "ENR",
            (None, _) => "",
        }
    }
}

/// Distance before a point a turn of `turn_deg` starts, nautical miles.
fn turn_lead_nm(ground_speed_kt: f64, turn_deg: f64) -> f64 {
    let radius = pow(ground_speed_kt, 2.0) / (GRAVITY_NM_PER_H2 * tan(TURN_BANK_DEG.to_radians()));
    let half_turn = (turn_deg.abs().min(150.0) / 2.0).to_radians();
    (radius * tan(half_turn)).min(MAX_LEAD_NM)
}
