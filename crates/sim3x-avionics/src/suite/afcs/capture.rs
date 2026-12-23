//! Armed modes becoming active.

use libm::cos;

use crate::earth::wrap_180;
use crate::navdata::ApproachGuidance;
use crate::suite::nav::{NavSource, SourceKind, VerticalKind};
use crate::suite::vnav::FULL_SCALE_FT;

use super::laws::{AirState, State};
use super::{Afcs, Lateral, Situation, Vertical};

/// Half of full scale: one dot.
const ONE_DOT: f64 = 0.5;
/// A glide slope or glidepath within this fraction of full scale is captured.
const PATH_CAPTURE: f64 = 0.12;
/// An altitude this close is held rather than captured, feet.
const HOLD_WITHIN_FT: f64 = 50.0;
/// Seconds before reaching an altitude its capture starts.
const CAPTURE_LEAD_S: f64 = 10.0;
/// A localizer is not captured further off its course than this, degrees.
const LOCALIZER_CONE_DEG: f64 = 105.0;
/// The selected altitude must be this far below for a descent to be captured, feet.
const DESCENT_ROOM_FT: f64 = 75.0;

impl Afcs {
    /// The lateral mode the selected source gives. There is none without a signal, nor,
    /// from a receiver, without a position.
    pub(super) fn lateral_for_source(situation: &Situation<'_>, state: &State) -> Option<Lateral> {
        let cdi = &situation.nav.cdi;
        cdi.right?;
        match cdi.kind {
            SourceKind::Gps => Some(Lateral::Gps),
            SourceKind::Vor => situation.sensed.gps.map(|_| Lateral::Vor),
            SourceKind::Localizer => {
                situation.sensed.gps?;
                localizer_course(state, cdi.course_deg)
            }
        }
    }

    /// The modes of the approach being flown that has a path of its own.
    pub(super) fn approach_path(situation: &Situation<'_>) -> Option<(Lateral, Vertical)> {
        let guidance = situation.fms.approach().map(|loaded| loaded.guidance);
        match (situation.nav.source, guidance) {
            (NavSource::Vloc(_), _) if situation.nav.cdi.kind == SourceKind::Localizer => {
                Some((Lateral::Localizer, Vertical::Glideslope))
            }
            (NavSource::Gps, Some(ApproachGuidance::Ils)) => {
                Some((Lateral::Localizer, Vertical::Glideslope))
            }
            (
                NavSource::Gps,
                Some(
                    ApproachGuidance::Lpv
                    | ApproachGuidance::LnavVnav
                    | ApproachGuidance::LnavPlusV,
                ),
            ) => Some((Lateral::Gps, Vertical::Glidepath)),
            _ => None,
        }
    }

    /// Captures the armed lateral mode when its course is near.
    pub(super) fn capture_lateral(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(armed) = self.lateral_armed else {
            return;
        };
        let cdi = &situation.nav.cdi;
        let mode = match (armed, cdi.kind) {
            (Lateral::Gps, SourceKind::Gps) | (Lateral::Vor, SourceKind::Vor) => armed,
            (Lateral::Localizer | Lateral::BackCourse, SourceKind::Localizer) => {
                let Some(course) = localizer_course(state, cdi.course_deg) else {
                    return;
                };
                // With a glide slope armed only the front course can be meant.
                let slope = self.path_armed == Some(Vertical::Glideslope);
                if slope && course == Lateral::BackCourse {
                    return;
                }
                course
            }
            _ => return,
        };
        let Some(right) = cdi.right else { return };
        let turn_room = cdi
            .across_nm
            .is_some_and(|across| across.abs() < turn_width_nm(state, cdi.course_deg));
        if right.abs() < ONE_DOT || turn_room {
            self.capture_as_lateral(mode);
        }
    }

    /// Captures the armed glide slope, glidepath or descent when it is reached.
    pub(super) fn capture_path(&mut self, situation: &Situation<'_>, state: &State) {
        let (Some(armed), Some(air)) = (self.path_armed, &state.air) else {
            return;
        };
        let reached = match armed {
            Vertical::Glidepath => {
                self.lateral == Lateral::Gps
                    && !situation.fms.suspended
                    && near_path(situation, VerticalKind::Glidepath)
            }
            Vertical::Glideslope => {
                self.lateral == Lateral::Localizer
                    && situation.sensed.gps.is_some()
                    && near_path(situation, VerticalKind::Glideslope)
            }
            Vertical::Profile => situation.vnav.path.is_some_and(|path| {
                let room_ft = air.altitude_ft - situation.selected_ft;
                let near = |above: f64| (-HOLD_WITHIN_FT..=FULL_SCALE_FT).contains(&above);
                path.above_ft.is_some_and(near) && room_ft > DESCENT_ROOM_FT
            }),
            _ => false,
        };
        if reached {
            self.path_armed = None;
            self.altitude_armed = None;
            self.capture_as_vertical(armed);
        }
    }

    /// Arms and captures the altitude the vertical mode is heading for.
    pub(super) fn capture_altitude(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(air) = &state.air else { return };
        let selected_ft = situation.selected_ft;
        if self.vertical.captures() {
            self.level_off(selected_ft, air, state);
            return;
        }
        if !self.vertical.seeks_altitude() {
            return;
        }
        // A descent ends at the higher of its own altitude and the selected one.
        let profile_ft = situation.vnav.path.map(|path| path.target_ft);
        let (mode, target) = match profile_ft {
            Some(target) if self.vertical == Vertical::Profile && target >= selected_ft => {
                (Vertical::ProfileCapture, target)
            }
            _ => (Vertical::SelectedCapture, selected_ft),
        };
        self.altitude_armed = Some(mode);
        let away = target - air.altitude_ft;
        let closing_ft = (air.vs_fpm / 60.0 * CAPTURE_LEAD_S).abs();
        let approaching = away * air.vs_fpm > 0.0 && away.abs() <= closing_ft;
        if approaching || (away.abs() < 20.0 && air.vs_fpm.abs() < 200.0) {
            self.reference.altitude_ft = target;
            self.altitude_armed = Some(Vertical::Altitude);
            self.capture_as_vertical(mode);
        }
    }

    /// Goes from the capture of an altitude to holding it.
    fn level_off(&mut self, selected_ft: f64, air: &AirState, state: &State) {
        let target = self.reference.altitude_ft;
        // Another altitude selected meanwhile is a new one to look for.
        if self.vertical == Vertical::SelectedCapture && selected_ft != target {
            self.select_vertical(Vertical::Pitch, state);
            return;
        }
        if (target - air.altitude_ft).abs() <= HOLD_WITHIN_FT {
            self.altitude_armed = None;
            self.reference.altitude_begun_ft = target;
            self.capture_as_vertical(Vertical::Altitude);
        }
    }
}

/// The course of a localizer the present heading leads onto; none without a heading.
fn localizer_course(state: &State, front_deg: f64) -> Option<Lateral> {
    let off = wrap_180(state.heading_deg? - front_deg).abs();
    Some(if off <= LOCALIZER_CONE_DEG {
        Lateral::Localizer
    } else {
        Lateral::BackCourse
    })
}

/// The aircraft is on the course and reaches the path of `kind`.
fn near_path(situation: &Situation<'_>, kind: VerticalKind) -> bool {
    let nav = situation.nav;
    let on_course = nav.cdi.right.is_some_and(|right| right.abs() < 1.0);
    let near = nav.vdi.is_some_and(|vdi| {
        vdi.kind == kind && !vdi.preview && vdi.up.is_some_and(|up| up.abs() < PATH_CAPTURE)
    });
    on_course && near
}

/// Width of the turn onto a course from the present track, nautical miles.
fn turn_width_nm(state: &State, course_deg: f64) -> f64 {
    let Some(track) = state.track_deg.or(state.heading_deg) else {
        return 0.0;
    };
    let turn = wrap_180(course_deg - track).abs().min(90.0).to_radians();
    // A standard-rate turn covers a circle in two minutes.
    let radius = state.speed_kt() / 60.0 * 2.0 / core::f64::consts::TAU;
    radius * (1.0 - cos(turn)) * 1.2
}
