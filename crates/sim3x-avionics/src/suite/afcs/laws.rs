//! The laws that turn the active modes into a pitch and a bank.

use libm::{asin, atan, tan};
use serde::{Deserialize, Serialize};

use crate::earth::{FEET_PER_NM, wrap_180, wrap_360};
use crate::suite::flight::blend;
use crate::suite::fms::{FlightPhase, PlanSource};
use crate::suite::nav::VerticalKind;
use crate::suite::selections::Selections;

use super::{Afcs, Commands, Lateral, Situation, SpeedLimit, Vertical};

/// Bank per degree of heading or track error.
const BANK_PER_DEG: f64 = 1.2;
/// Steepest angle a course is intercepted at, degrees.
const MAX_INTERCEPT_DEG: f64 = 45.0;
/// Time constant of closing on a course, seconds.
const COURSE_TAU_S: f64 = 22.0;
/// Time constant of closing on a height or a path, seconds.
const HEIGHT_TAU_S: f64 = 8.0;
/// Time constant of closing on an airspeed, seconds.
const SPEED_TAU_S: f64 = 8.0;
/// Greatest vertical speed altitude hold uses, feet per minute.
const HOLD_LIMIT_FPM: f64 = 500.0;
/// Greatest correction about a glide slope or descent, feet per minute.
const PATH_LIMIT_FPM: f64 = 500.0;
/// Pitch that changes speed by a knot per second, degrees.
const PITCH_PER_KT_S: f64 = 3.0;
/// Fastest change of the bank command, degrees per second.
const ROLL_RATE_DPS: f64 = 6.0;
/// Fastest change of the pitch command, degrees per second.
const PITCH_RATE_DPS: f64 = 2.5;
/// Time constant of the angle between the pitch and the flight path, seconds.
const INCIDENCE_TAU_S: f64 = 2.0;
/// Time constant of the pitch airspeed hold works about, seconds.
const PITCH_TAU_S: f64 = 1.5;
/// Feet per minute in a knot.
const FPM_PER_KT: f64 = FEET_PER_NM / 60.0;
/// Speed the laws go by when neither the air data nor the position gives one, knots.
const ASSUMED_SPEED_KT: f64 = 100.0;
/// Slower than this the laws no longer grow more sensitive, knots.
const SLOWEST_KT: f64 = 40.0;
/// Distance assumed to a glide slope's transmitter when none is known, nautical miles.
const ASSUMED_SLOPE_NM: f64 = 4.0;

/// What the laws read.
#[derive(Debug, Clone, Copy)]
pub(in crate::suite) struct State {
    pub(super) pitch_deg: f64,
    pub(super) roll_deg: f64,
    pub(super) heading_deg: Option<f64>,
    pub(super) track_deg: Option<f64>,
    pub(super) ground_speed_kt: Option<f64>,
    pub(super) selected_ft: f64,
    /// What the air data add; the attitude alone is enough to hold itself.
    pub(super) air: Option<AirState>,
}

/// What the laws read from the air data.
#[derive(Debug, Clone, Copy)]
pub(in crate::suite) struct AirState {
    pub(super) ias_kt: f64,
    pub(super) tas_kt: f64,
    pub(super) accel_kt_s: f64,
    pub(super) vs_fpm: f64,
    pub(super) altitude_ft: f64,
}

impl State {
    /// Speed over the ground, or through the air while the position is not known.
    pub(super) fn speed_kt(&self) -> f64 {
        let through_air = self.air.map(|air| air.tas_kt);
        self.ground_speed_kt
            .or(through_air)
            .unwrap_or(ASSUMED_SPEED_KT)
            .max(SLOWEST_KT)
    }

    /// Bank of a standard-rate turn, degrees.
    fn standard_rate_deg(&self) -> f64 {
        let tas_kt = self.air.map_or(self.speed_kt(), |air| air.tas_kt);
        atan(0.002_746 * tas_kt.max(SLOWEST_KT)).to_degrees()
    }
}

impl AirState {
    /// Angle of climb of `vs_fpm` at the present speed, degrees.
    fn climb_deg(&self, vs_fpm: f64) -> f64 {
        let along = self.tas_kt.max(SLOWEST_KT) * FPM_PER_KT;
        asin((vs_fpm / along).clamp(-0.5, 0.5)).to_degrees()
    }
}

/// Quantities the laws carry from step to step.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(super) struct Laws {
    incidence_deg: Option<f64>,
    pitch_deg: Option<f64>,
    last: Option<Commands>,
}

impl Laws {
    /// Forgets the last commands while the director is off, and keeps the averages.
    pub(super) fn rest(&mut self, state: &State) {
        self.last = None;
        self.incidence_deg = state
            .air
            .map(|air| state.pitch_deg - air.climb_deg(air.vs_fpm));
        self.pitch_deg = Some(state.pitch_deg);
    }

    fn follow(&mut self, state: &State, dt_s: f64) {
        if let Some(air) = &state.air {
            let incidence = state.pitch_deg - air.climb_deg(air.vs_fpm);
            let was = self.incidence_deg.unwrap_or(incidence);
            self.incidence_deg = Some(was + (incidence - was) * blend(dt_s, INCIDENCE_TAU_S));
        }
        let was = self.pitch_deg.unwrap_or(state.pitch_deg);
        self.pitch_deg = Some(was + (state.pitch_deg - was) * blend(dt_s, PITCH_TAU_S));
    }

    /// Pitch that climbs at `vs_fpm`.
    fn pitch_for_climb(&self, air: &AirState, vs_fpm: f64) -> f64 {
        self.incidence_deg.unwrap_or(0.0) + air.climb_deg(vs_fpm)
    }

    /// Pitch that brings the airspeed to `ias_kt`.
    fn pitch_for_speed(&self, air: &AirState, ias_kt: f64) -> f64 {
        let wanted = ((ias_kt - air.ias_kt) / SPEED_TAU_S).clamp(-1.5, 1.5);
        self.pitch_deg.unwrap_or(0.0) + (air.accel_kt_s - wanted) * PITCH_PER_KT_S
    }

    /// Moves from the last commands toward `asked` no faster than the servos may.
    fn limited(&mut self, asked: Commands, state: &State, dt_s: f64) -> Commands {
        let last = self.last.unwrap_or(Commands {
            roll_deg: state.roll_deg,
            pitch_deg: state.pitch_deg,
        });
        let toward = |from: f64, to: f64, rate: f64| from + (to - from).clamp(-rate, rate);
        let moved = Commands {
            roll_deg: toward(last.roll_deg, asked.roll_deg, ROLL_RATE_DPS * dt_s),
            pitch_deg: toward(last.pitch_deg, asked.pitch_deg, PITCH_RATE_DPS * dt_s),
        };
        self.last = Some(moved);
        moved
    }
}

impl Afcs {
    pub(super) fn fly(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        selections: &Selections,
        dt_s: f64,
    ) -> Commands {
        self.laws.follow(state, dt_s);
        let limits = situation.limits;
        let roll = self.roll(situation, state, selections);
        let pitch = self.pitch(situation, state);
        let pitch = self.within_speeds(pitch, situation, state.air.as_ref());
        let asked = Commands {
            roll_deg: roll.clamp(-limits.bank_deg, limits.bank_deg),
            pitch_deg: pitch.clamp(limits.pitch_deg[0], limits.pitch_deg[1]),
        };
        self.laws.limited(asked, state, dt_s)
    }

    fn roll(&self, situation: &Situation<'_>, state: &State, selections: &Selections) -> f64 {
        let standard = state.standard_rate_deg();
        match self.lateral {
            Lateral::Roll => self.reference.roll_deg,
            Lateral::Heading | Lateral::Track => {
                (selections.heading_turn_deg * BANK_PER_DEG).clamp(-standard, standard)
            }
            Lateral::Gps => self.follow_plan(situation, state),
            Lateral::Vor | Lateral::Localizer => {
                let cdi = &situation.nav.cdi;
                course_bank(state, cdi.course_deg, cdi.across_nm.unwrap_or(0.0))
                    .clamp(-standard, standard)
            }
            Lateral::BackCourse => {
                let cdi = &situation.nav.cdi;
                let back = wrap_360(cdi.course_deg + 180.0);
                course_bank(state, back, -cdi.across_nm.unwrap_or(0.0)).clamp(-standard, standard)
            }
            Lateral::Level | Lateral::Takeoff | Lateral::GoAround => 0.0,
        }
    }

    fn follow_plan(&self, situation: &Situation<'_>, state: &State) -> f64 {
        let Some(guidance) = situation.fms.guidance else {
            return 0.0;
        };
        let course = wrap_360(guidance.course_deg - situation.variation_deg);
        // A navigator steers by bank and is held to the director's own limit; about the
        // plan of the display every turn is a standard-rate one.
        let limit = match (situation.fms.source, guidance.phase) {
            (PlanSource::Internal, _) => state.standard_rate_deg(),
            (PlanSource::Navigator, FlightPhase::Approach) => 20.0,
            (PlanSource::Navigator, _) => 25.0,
        };
        course_bank(state, course, guidance.across_nm).clamp(-limit, limit)
    }

    fn pitch(&self, situation: &Situation<'_>, state: &State) -> f64 {
        let reference = &self.reference;
        let Some(air) = &state.air else {
            return match self.vertical {
                Vertical::Takeoff | Vertical::GoAround => situation.limits.takeoff_pitch_deg,
                _ => reference.pitch_deg,
            };
        };
        let climb = |vs_fpm: f64| self.laws.pitch_for_climb(air, vs_fpm);
        let toward_height = |target_ft: f64, limit_fpm: f64| {
            let wanted = (target_ft - air.altitude_ft) * 60.0 / HEIGHT_TAU_S;
            climb(wanted.clamp(-limit_fpm, limit_fpm))
        };
        match self.vertical {
            Vertical::Pitch => reference.pitch_deg,
            Vertical::Altitude => toward_height(reference.altitude_ft, HOLD_LIMIT_FPM),
            Vertical::SelectedCapture | Vertical::ProfileCapture => {
                toward_height(reference.altitude_ft, air.vs_fpm.abs().max(HOLD_LIMIT_FPM))
            }
            Vertical::VerticalSpeed => climb(reference.vs_fpm),
            Vertical::Airspeed => self.laws.pitch_for_speed(air, reference.ias_kt),
            Vertical::Profile => situation.vnav.path.map_or(reference.pitch_deg, |path| {
                let above = path.above_ft.unwrap_or(0.0);
                // The path is rejoined by descending more or less steeply, never by
                // climbing.
                climb(about_path(path.path_fpm, -above).min(0.0))
            }),
            Vertical::Glidepath => situation.fms.glidepath.map_or(reference.pitch_deg, |path| {
                climb(about_path(path.path_fpm, path.up_ft))
            }),
            Vertical::Glideslope => {
                slope_climb(situation, state).map_or(reference.pitch_deg, climb)
            }
            Vertical::Level => climb(0.0),
            Vertical::Takeoff | Vertical::GoAround => situation.limits.takeoff_pitch_deg,
        }
    }

    /// Keeps the airspeed inside the limits the autopilot may fly at.
    fn within_speeds(
        &mut self,
        pitch: f64,
        situation: &Situation<'_>,
        air: Option<&AirState>,
    ) -> f64 {
        let [slowest, fastest] = situation.limits.speed_kt;
        self.limit = None;
        let Some(air) = air.filter(|_| !situation.sensed.on_ground) else {
            return pitch;
        };
        let slow = self.laws.pitch_for_speed(air, slowest);
        if air.ias_kt < slowest + 3.0 && slow < pitch {
            self.limit = Some(SpeedLimit::Minimum);
            return slow;
        }
        let fast = self.laws.pitch_for_speed(air, fastest);
        if air.ias_kt > fastest - 3.0 && fast > pitch {
            self.limit = Some(SpeedLimit::Maximum);
            return fast;
        }
        pitch
    }
}

/// Bank that closes on and then follows a magnetic course the aircraft is `across_nm` to
/// the right of.
fn course_bank(state: &State, course_deg: f64, across_nm: f64) -> f64 {
    let Some(track) = state.track_deg.or(state.heading_deg) else {
        return 0.0;
    };
    let speed = state.speed_kt();
    let per_nm = 1.0_f64.to_degrees() / (COURSE_TAU_S * speed / 3_600.0);
    let intercept = (across_nm * per_nm).clamp(-MAX_INTERCEPT_DEG, MAX_INTERCEPT_DEG);
    wrap_180(course_deg - intercept - track) * BANK_PER_DEG
}

/// Vertical speed that rejoins a path `up_ft` above the aircraft descending at `path_fpm`.
fn about_path(path_fpm: f64, up_ft: f64) -> f64 {
    path_fpm + (up_ft * 60.0 / HEIGHT_TAU_S).clamp(-PATH_LIMIT_FPM, PATH_LIMIT_FPM)
}

/// Vertical speed that follows the glide slope being received, feet per minute.
fn slope_climb(situation: &Situation<'_>, state: &State) -> Option<f64> {
    let vdi = situation.nav.vdi?;
    let up_deg = vdi
        .up
        .filter(|_| vdi.kind == VerticalKind::Glideslope)
        .map(|up| up * 0.7)?;
    let here = situation.sensed.gps.map(|fix| fix.at);
    let path = situation.fms.final_path;
    let distance = path
        .zip(here)
        .map_or(ASSUMED_SLOPE_NM, |(path, at)| {
            at.distance_nm(path.threshold)
        })
        .max(0.2);
    let angle = path.map_or(3.0, |path| path.angle_deg);
    let speed = state.speed_kt();
    let path_fpm = -speed * FPM_PER_KT * tan(angle.to_radians());
    let up_ft = tan(up_deg.to_radians()) * distance * FEET_PER_NM;
    Some(about_path(path_fpm, up_ft))
}
