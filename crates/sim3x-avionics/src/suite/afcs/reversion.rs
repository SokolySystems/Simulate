//! Modes ending because what they follow has gone.
//!
//! A mode whose data are lost gives way to the default of its axis: roll hold, wings level,
//! or pitch hold at the last pitch. Its annunciation flashes until the pilot answers.

use crate::navdata::FixRole;
use crate::suite::nav::{SourceKind, VerticalKind};
use crate::suite::vnav::VnavPath;

use super::laws::State;
use super::modes::Rejoin;
use super::{Afcs, FLASH_S, Lateral, Situation, SpeedLimit, Vertical};

/// A descent is given up this far from its path while the speed is limited, feet.
const PROFILE_LOST_FT: f64 = 200.0;

impl Afcs {
    /// Ends every mode whose data have gone.
    pub(super) fn check_modes(&mut self, situation: &Situation<'_>, state: &State) {
        self.arm_switched_localizer(situation);
        if !self.lateral_holds(situation, state) {
            self.lose_lateral(state);
        }
        if !self.vertical_holds(situation, state) {
            self.lose_vertical(state);
        }
        if state.air.is_none() {
            self.altitude_armed = None;
        }
        self.drop_stray_path();
    }

    /// When the navigation source changes itself to the localizer of the approach, the
    /// satellite course is followed on until the localizer is captured.
    fn arm_switched_localizer(&mut self, situation: &Situation<'_>) {
        let switched = situation.nav.switched_itself;
        let now = switched && !core::mem::replace(&mut self.source_switched, switched);
        if now && self.lateral == Lateral::Gps && self.lateral_armed.is_none() {
            self.lateral_armed = Some(Lateral::Localizer);
        }
    }

    fn lateral_holds(&self, situation: &Situation<'_>, state: &State) -> bool {
        let cdi = &situation.nav.cdi;
        // What a receiver gives is flown only by an aircraft that knows where it is.
        let located = situation.sensed.gps.is_some();
        let received = |kind| located && cdi.kind == kind && cdi.right.is_some();
        match self.lateral {
            Lateral::Heading => state.heading_deg.is_some(),
            Lateral::Track => state.track_deg.is_some(),
            Lateral::Gps => {
                let past_final = situation
                    .fms
                    .leg
                    .as_ref()
                    .is_some_and(|leg| leg.to.role == FixRole::MissedApproachPoint);
                // On the final approach only the localizer may lead to the runway.
                let waits = situation.nav.switched_itself && !past_final;
                situation.fms.guidance.is_some() && (cdi.kind == SourceKind::Gps || waits)
            }
            Lateral::Vor => received(SourceKind::Vor),
            Lateral::Localizer | Lateral::BackCourse => received(SourceKind::Localizer),
            Lateral::Roll | Lateral::Level | Lateral::Takeoff | Lateral::GoAround => true,
        }
    }

    fn vertical_holds(&self, situation: &Situation<'_>, state: &State) -> bool {
        if state.air.is_none() && !self.vertical.flies_without_air_data() {
            return false;
        }
        let signal = |kind| {
            let vdi = situation.nav.vdi;
            vdi.is_some_and(|vdi| vdi.kind == kind && !vdi.preview && vdi.up.is_some())
        };
        match self.vertical {
            Vertical::Glidepath => signal(VerticalKind::Glidepath),
            Vertical::Glideslope => {
                situation.sensed.gps.is_some() && signal(VerticalKind::Glideslope)
            }
            Vertical::Profile => {
                let far = |path: VnavPath| {
                    path.above_ft
                        .is_some_and(|above| above.abs() > PROFILE_LOST_FT)
                };
                let hurried = self.limit == Some(SpeedLimit::Maximum);
                situation.vnav.following() && !(hurried && situation.vnav.path.is_some_and(far))
            }
            _ => true,
        }
    }

    /// Rolls the wings level because the lateral mode has nothing to follow any more.
    fn lose_lateral(&mut self, state: &State) {
        let lost = self.lateral;
        self.flashing.lost_lateral = Some((lost, FLASH_S));
        self.flashing.lateral_s = 0.0;
        self.lateral = Lateral::Roll;
        self.reference.roll_deg = 0.0;
        // The station may come back; a localizer or a plan is chosen anew.
        self.lateral_armed = (lost == Lateral::Vor).then_some(Lateral::Vor);
        if lost.navigates() {
            self.path_armed = self.path_armed.filter(|path| !path.is_approach_path());
            if self.vertical.is_approach_path() {
                self.lose_vertical(state);
            }
        }
    }

    /// Holds the pitch because the vertical mode has nothing to follow any more.
    fn lose_vertical(&mut self, state: &State) {
        let lost = self.vertical;
        self.flashing.lost_vertical = Some((lost, FLASH_S));
        self.flashing.vertical_s = 0.0;
        self.vertical = Vertical::Pitch;
        self.reference.pitch_deg = state.pitch_deg;
        self.altitude_armed = state.air.map(|_| Vertical::SelectedCapture);
        // The descent may be met again, but not where it was just given up.
        if lost == Vertical::Profile {
            self.path_armed = Some(Vertical::Profile);
            self.rejoin = Rejoin::Crossing;
        }
    }

    /// A path of an approach is flown only along its course: without that active or
    /// armed it is not armed either.
    pub(super) fn drop_stray_path(&mut self) {
        let course = match self.path_armed {
            Some(Vertical::Glideslope) => Lateral::Localizer,
            Some(Vertical::Glidepath) => Lateral::Gps,
            _ => return,
        };
        if self.lateral != course && self.lateral_armed != Some(course) {
            self.path_armed = None;
        }
    }

    /// The receiver being followed is tuned to another station, or the pilot chose another
    /// source.
    pub(in crate::suite) fn source_changed(&mut self, situation: &Situation<'_>) {
        if !self.lateral.navigates() {
            return;
        }
        let Some(state) = situation.state() else {
            return;
        };
        let armed = self.lateral_armed.filter(|mode| mode.follows_localizer());
        let path = self.path_armed;
        self.lose_lateral(&state);
        // An approach armed ahead of its localizer goes on waiting for it.
        if armed.is_some() {
            self.lateral_armed = armed;
            self.path_armed = path;
        }
    }
}
