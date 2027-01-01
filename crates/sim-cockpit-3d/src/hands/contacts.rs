//! Validate both contacts against the same preview before emitting either action.
use super::{
    press::PressOutcome,
    steps::{CockpitWork, work_action},
};
use crate::{geometry::SpringPair, pick::PickDetail};
use sim_aircraft_systems::Place;
use sim_core::{ControlWork, CrewAction};

pub(super) fn close(
    pair: &SpringPair,
    detail: &PickDetail,
    inv: &mut CockpitWork<'_>,
    out: &mut Vec<CrewAction>,
) -> bool {
    let id = detail.hit.control;
    let Some(&end) = detail.touch_idx.and_then(|i| pair.ends.get(i)) else {
        return false;
    };
    let at_rest = |id, at| {
        inv.ahead
            .standing(id)
            .is_some_and(|s| s.at == Place::Detent(at))
    };
    if !at_rest(id, pair.neutral) || !at_rest(pair.button, pair.released) {
        return false;
    }
    let arm = ControlWork::ToDetent(u8::from(pair.released == 0));
    let direction = ControlWork::ToDetent(end);
    let mut trial = inv.ahead.clone();
    if inv.cockpit.work(&mut trial, pair.button, arm).is_err()
        || inv.cockpit.work(&mut trial, id, direction).is_err()
    {
        return false;
    }
    out.extend([work_action(pair.button, arm), work_action(id, direction)]);
    *inv.ahead = trial;
    true
}

pub(super) const fn held() -> PressOutcome {
    PressOutcome {
        is_guard: false,
        button_press: false,
        momentary_press: true,
        toggled_guard_open: false,
    }
}
