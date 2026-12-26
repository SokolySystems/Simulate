//! The push of a knob without ends. One pointer both turns and pushes it: a drag turns, a
//! click pushes, and a hand that stays still on it holds it in.

use sim_aircraft_systems::{Cockpit, ControlId, Place, Positions};
use sim_core::{ControlWork, CrewAction, SimInstant};

use super::PointerSession;
use super::steps::{CockpitWork, pushed, work_all};
use crate::geometry::CockpitScene;
use crate::pick::PickDetail;

/// How long a hand stays still on a knob before it holds it in, seconds. Until then it may
/// yet begin to turn it.
const STILL_S: f64 = 0.3;

/// What a hand on a control does with the button behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Push {
    /// Nothing: it has none.
    None,
    /// It is on the knob since this instant and has not pushed.
    Waiting(ControlId, SimInstant),
    /// It holds the button in.
    In(ControlId),
}

impl Push {
    /// The hand was put on the control of `detail` at `now`.
    pub(super) fn begun(
        scene: &CockpitScene,
        detail: &PickDetail,
        on_guard: bool,
        now: SimInstant,
    ) -> Self {
        let control = scene.controls.get(detail.ctrl_idx);
        match control.and_then(|control| control.push) {
            Some(button) if !on_guard => Self::Waiting(button, now),
            _ => Self::None,
        }
    }

    /// The button the hand holds in.
    pub(super) const fn held_in(self) -> Option<ControlId> {
        match self {
            Self::In(button) => Some(button),
            Self::None | Self::Waiting(..) => None,
        }
    }

    /// The hand goes. `clicked` when it did nothing else there.
    pub(super) fn finish(
        self,
        clicked: bool,
        inv: &mut CockpitWork<'_>,
        out: &mut Vec<CrewAction>,
    ) {
        match self {
            Self::Waiting(button, _) if clicked => {
                push_in(button, inv, out);
                work_all(&button, inv, [ControlWork::Release], out);
            }
            Self::In(button) => {
                work_all(&button, inv, [ControlWork::Release], out);
            }
            Self::None | Self::Waiting(..) => {}
        }
    }
}

fn push_in(button: ControlId, inv: &mut CockpitWork<'_>, out: &mut Vec<CrewAction>) -> bool {
    let at = inv.ahead.standing(button).map(|standing| standing.at);
    let (Some(control), Some(Place::Detent(at))) = (inv.cockpit.control(button), at) else {
        return false;
    };
    let work = ControlWork::ToDetent(pushed(control, at));
    work_all(&button, inv, [work], out)
}

impl PointerSession {
    /// Pushes the knobs that a hand has stayed still on until `now`. To be called in every
    /// frame, since a hand that does nothing sends no event.
    pub fn stay(
        &mut self,
        now: SimInstant,
        cockpit: &Cockpit,
        positions: &Positions,
    ) -> Vec<CrewAction> {
        self.update(now);
        let still =
            |since: SimInstant| now > since && now.duration_since(since).as_seconds() >= STILL_S;
        let mut out = Vec::new();
        let mut ahead = self.shown(positions, now).clone();
        for hold in self.hands.values_mut().filter(|hold| !hold.dragged) {
            let Push::Waiting(button, since) = hold.push else {
                continue;
            };
            let mut inv = CockpitWork {
                cockpit,
                ahead: &mut ahead,
            };
            if still(since) && push_in(button, &mut inv, &mut out) {
                hold.push = Push::In(button);
            }
        }
        self.commit_ahead(now, ahead, !out.is_empty());
        out
    }
}
