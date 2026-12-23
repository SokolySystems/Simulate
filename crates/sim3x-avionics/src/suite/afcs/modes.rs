//! The modes of the flight director and the changes between them.

use libm::{cos, round};
use serde::{Deserialize, Serialize};

use crate::earth::wrap_180;
use crate::navdata::ApproachGuidance;

use super::laws::State;
use super::{Afcs, FLASH_S, Situation};
use crate::suite::nav::{NavSource, SourceKind, VerticalKind};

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

/// A lateral mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lateral {
    /// Holds a bank.
    #[default]
    Roll,
    /// Flies the selected heading.
    Heading,
    /// Flies the selected ground track.
    Track,
    /// Follows the satellite navigator.
    Gps,
    /// Follows a radial.
    Vor,
    /// Follows a localizer's front course.
    Localizer,
    /// Follows a localizer's back course.
    BackCourse,
    /// Wings level.
    Level,
    /// Wings level for the takeoff.
    Takeoff,
    /// Wings level for the go-around.
    GoAround,
}

impl Lateral {
    /// The annunciation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Roll => "ROL",
            Self::Heading => "HDG",
            Self::Track => "TRK",
            Self::Gps => "GPS",
            Self::Vor => "VOR",
            Self::Localizer => "LOC",
            Self::BackCourse => "BC",
            Self::Level => "LVL",
            Self::Takeoff => "TO",
            Self::GoAround => "GA",
        }
    }

    /// The mode follows a navigation source.
    #[must_use]
    pub const fn navigates(self) -> bool {
        matches!(
            self,
            Self::Gps | Self::Vor | Self::Localizer | Self::BackCourse
        )
    }
}

/// A vertical mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Vertical {
    /// Holds a pitch.
    #[default]
    Pitch,
    /// Levels off at the selected altitude.
    SelectedCapture,
    /// Levels off at the altitude of the vertical profile.
    ProfileCapture,
    /// Holds an altitude.
    Altitude,
    /// Holds a vertical speed.
    VerticalSpeed,
    /// Holds an airspeed.
    Airspeed,
    /// Follows a descent.
    Profile,
    /// Follows a satellite glidepath.
    Glidepath,
    /// Follows a glide slope.
    Glideslope,
    /// Zero vertical speed.
    Level,
    /// A pitch for the takeoff.
    Takeoff,
    /// A pitch for the go-around.
    GoAround,
}

impl Vertical {
    /// The annunciation.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pitch => "PIT",
            Self::SelectedCapture => "ALTS",
            Self::ProfileCapture => "ALTV",
            Self::Altitude => "ALT",
            Self::VerticalSpeed => "VS",
            Self::Airspeed => "IAS",
            Self::Profile => "VNAV",
            Self::Glidepath => "GP",
            Self::Glideslope => "GS",
            Self::Level => "LVL",
            Self::Takeoff => "TO",
            Self::GoAround => "GA",
        }
    }

    /// The mode climbs or descends to the selected altitude, so its capture is armed.
    const fn seeks_altitude(self) -> bool {
        matches!(
            self,
            Self::Pitch
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::Takeoff
                | Self::GoAround
                | Self::Profile
        )
    }
}

impl Afcs {
    /// Makes `mode` active because the pilot asked for it.
    pub(super) fn select_lateral(&mut self, mode: Lateral, state: &State) {
        self.lateral = mode;
        self.flashing.lateral_s = 0.0;
        self.flashing.lost_lateral = None;
        if mode == Lateral::Roll {
            self.reference.roll_deg = held_bank(state.roll_deg);
        }
    }

    /// Makes `mode` active because the pilot asked for it.
    pub(super) fn select_vertical(&mut self, mode: Vertical, state: &State) {
        self.vertical = mode;
        self.flashing.vertical_s = 0.0;
        self.flashing.lost_vertical = None;
        let reference = &mut self.reference;
        match mode {
            Vertical::Pitch => reference.pitch_deg = round(state.pitch_deg * 2.0) / 2.0,
            Vertical::Altitude => {
                reference.altitude_ft = round(state.altitude_ft / 10.0) * 10.0;
                reference.altitude_begun_ft = reference.altitude_ft;
            }
            Vertical::VerticalSpeed => {
                reference.vs_fpm = round(state.vs_fpm / 100.0) * 100.0;
            }
            Vertical::Airspeed => reference.ias_kt = round(state.ias_kt),
            _ => {}
        }
        if !mode.seeks_altitude() {
            self.altitude_armed = None;
        }
    }

    fn capture_as_lateral(&mut self, mode: Lateral) {
        self.lateral = mode;
        self.lateral_armed = None;
        self.flashing.lateral_s = FLASH_S;
    }

    fn capture_as_vertical(&mut self, mode: Vertical) {
        self.vertical = mode;
        self.flashing.vertical_s = FLASH_S;
    }

    /// The lateral mode the selected source gives, or why there is none.
    pub(super) fn lateral_for_source(
        situation: &Situation<'_>,
        state: &State,
        approach: bool,
    ) -> Option<Lateral> {
        let nav = situation.nav;
        nav.cdi.right?;
        match nav.cdi.kind {
            SourceKind::Gps => Some(Lateral::Gps),
            SourceKind::Vor => Some(Lateral::Vor),
            SourceKind::Localizer => {
                let off = wrap_180(state.heading_deg? - nav.cdi.course_deg).abs();
                if off <= LOCALIZER_CONE_DEG {
                    Some(Lateral::Localizer)
                } else if approach {
                    None
                } else {
                    Some(Lateral::BackCourse)
                }
            }
        }
    }

    /// Ends a lateral mode whose data has gone.
    pub(super) fn check_lateral(&mut self, situation: &Situation<'_>, state: &State) {
        let kind = situation.nav.cdi.kind;
        let valid = situation.nav.cdi.right.is_some();
        let keeps = match self.lateral {
            Lateral::Heading => state.heading_deg.is_some(),
            Lateral::Track => state.track_deg.is_some(),
            // Satellite guidance steers until an armed localizer is captured.
            Lateral::Gps => {
                situation.fms.guidance.is_some()
                    && (kind == SourceKind::Gps || self.lateral_armed.is_some())
            }
            Lateral::Vor => valid && kind == SourceKind::Vor,
            Lateral::Localizer | Lateral::BackCourse => valid && kind == SourceKind::Localizer,
            _ => true,
        };
        if !keeps {
            let lost = self.lateral;
            self.flashing.lost_lateral = Some((lost, FLASH_S));
            self.lateral = Lateral::Roll;
            // A reversion rolls the wings level.
            self.reference.roll_deg = 0.0;
            self.lateral_armed = (lost == Lateral::Vor).then_some(Lateral::Vor);
            if matches!(self.vertical, Vertical::Glidepath | Vertical::Glideslope) {
                self.revert_vertical(state);
            }
            self.path_armed = None;
        }
    }

    /// Ends a vertical mode whose data has gone.
    pub(super) fn check_vertical(&mut self, situation: &Situation<'_>) {
        let signal = |kind| {
            situation
                .nav
                .vdi
                .is_some_and(|vdi| vdi.kind == kind && vdi.up.is_some())
        };
        let keeps = match self.vertical {
            Vertical::Glidepath => signal(VerticalKind::Glidepath),
            Vertical::Glideslope => signal(VerticalKind::Glideslope),
            Vertical::Profile => situation.vnav.following(),
            _ => true,
        };
        if !keeps && let Some(state) = situation.state() {
            let was_profile = self.vertical == Vertical::Profile;
            self.revert_vertical(&state);
            if was_profile {
                self.path_armed = Some(Vertical::Profile);
            }
        }
    }

    /// The station being followed is no longer tuned.
    pub(in crate::suite) fn retuned(&mut self) {
        if matches!(
            self.lateral,
            Lateral::Vor | Lateral::Localizer | Lateral::BackCourse
        ) {
            self.flashing.lost_lateral = Some((self.lateral, FLASH_S));
            self.lateral = Lateral::Roll;
            self.reference.roll_deg = 0.0;
            self.lateral_armed = None;
            self.path_armed = None;
            if self.vertical == Vertical::Glideslope {
                self.flashing.lost_vertical = Some((self.vertical, FLASH_S));
                self.vertical = Vertical::Pitch;
                self.reference.pitch_deg = self.commands.map_or(0.0, |asked| asked.pitch_deg);
            }
        }
    }

    fn revert_vertical(&mut self, state: &State) {
        self.flashing.lost_vertical = Some((self.vertical, FLASH_S));
        self.vertical = Vertical::Pitch;
        self.reference.pitch_deg = state.pitch_deg;
    }

    /// Captures the armed lateral mode when its course is near.
    pub(super) fn capture_lateral(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(armed) = self.lateral_armed else {
            return;
        };
        let cdi = &situation.nav.cdi;
        let matches_source = match armed {
            Lateral::Gps => cdi.kind == SourceKind::Gps,
            Lateral::Vor => cdi.kind == SourceKind::Vor,
            Lateral::Localizer | Lateral::BackCourse => cdi.kind == SourceKind::Localizer,
            _ => false,
        };
        let (true, Some(right)) = (matches_source, cdi.right) else {
            return;
        };
        if armed == Lateral::Localizer
            && state
                .heading_deg
                .is_none_or(|hdg| wrap_180(hdg - cdi.course_deg).abs() > LOCALIZER_CONE_DEG)
        {
            return;
        }
        let turn_room = cdi
            .across_nm
            .is_some_and(|across| across.abs() < turn_width_nm(state, cdi.course_deg));
        if right.abs() < ONE_DOT || turn_room {
            self.capture_as_lateral(armed);
        }
    }

    /// Captures the armed glide slope, glidepath or descent when it is reached.
    pub(super) fn capture_path(&mut self, situation: &Situation<'_>, state: &State) {
        let Some(armed) = self.path_armed else {
            return;
        };
        let reached = match armed {
            Vertical::Glidepath | Vertical::Glideslope => {
                let kind = if armed == Vertical::Glidepath {
                    VerticalKind::Glidepath
                } else {
                    VerticalKind::Glideslope
                };
                let on_course = matches!(self.lateral, Lateral::Gps | Lateral::Localizer)
                    && situation.nav.cdi.right.is_some_and(|r| r.abs() < 1.0);
                let near = situation.nav.vdi.is_some_and(|vdi| {
                    vdi.kind == kind && !vdi.preview && vdi.up.is_some_and(|up| up < PATH_CAPTURE)
                });
                on_course && near && !situation.fms.suspended
            }
            Vertical::Profile => situation.vnav.path.is_some_and(|path| {
                path.above_ft.is_some_and(|above| above > -HOLD_WITHIN_FT)
                    && state.altitude_ft - path.target_ft > DESCENT_ROOM_FT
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
    pub(super) fn capture_altitude(
        &mut self,
        situation: &Situation<'_>,
        state: &State,
        selected_ft: f64,
    ) {
        if self.vertical.seeks_altitude() {
            let profile_ft = situation.vnav.path.map(|path| path.target_ft);
            self.altitude_armed = Some(match profile_ft {
                Some(target) if self.vertical == Vertical::Profile && target >= selected_ft => {
                    Vertical::ProfileCapture
                }
                _ => Vertical::SelectedCapture,
            });
        }
        let target = match self.altitude_armed.or(Some(self.vertical)) {
            Some(Vertical::ProfileCapture) => situation
                .vnav
                .path
                .map_or(self.reference.altitude_ft, |path| path.target_ft),
            Some(Vertical::SelectedCapture) => selected_ft,
            _ => return,
        };
        let away = target - state.altitude_ft;
        let capturing = matches!(
            self.vertical,
            Vertical::SelectedCapture | Vertical::ProfileCapture
        );
        if capturing {
            if away.abs() <= HOLD_WITHIN_FT {
                self.altitude_armed = None;
                self.reference.altitude_ft = target;
                self.reference.altitude_begun_ft = target;
                self.capture_as_vertical(Vertical::Altitude);
            }
            return;
        }
        let closing_ft = (state.vs_fpm / 60.0 * CAPTURE_LEAD_S).abs();
        let approaching = away * state.vs_fpm > 0.0 && away.abs() <= closing_ft;
        if approaching || (away.abs() < 20.0 && state.vs_fpm.abs() < 200.0) {
            let mode = self.altitude_armed.take().unwrap_or_default();
            self.reference.altitude_ft = target;
            self.capture_as_vertical(mode);
        }
    }

    /// Whether the approach being flown has a path of its own to arm.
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
}

/// The bank roll hold keeps when it begins at `roll_deg`.
fn held_bank(roll_deg: f64) -> f64 {
    if roll_deg.abs() < 6.0 {
        0.0
    } else {
        roll_deg.clamp(-20.0, 20.0)
    }
}

/// Width of the turn onto a course from the present track, nautical miles.
fn turn_width_nm(state: &State, course_deg: f64) -> f64 {
    let Some(track) = state.track_deg.or(state.heading_deg) else {
        return 0.0;
    };
    let turn = wrap_180(course_deg - track).abs().min(90.0).to_radians();
    let speed = state.ground_speed_kt.unwrap_or(state.tas_kt);
    // A standard-rate turn covers a circle in two minutes.
    let radius = speed / 60.0 * 2.0 / core::f64::consts::TAU;
    radius * (1.0 - cos(turn)) * 1.2
}
