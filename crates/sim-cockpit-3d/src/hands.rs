//! Mapping pointer, drag, guard, wheel, and cancel events onto [`CrewAction::WorkControl`].

use std::collections::{BTreeMap, BTreeSet};

use sim_aircraft_systems::{Cockpit, Control, ControlId, Place, Positions};
use sim_core::{ControlWork, CrewAction, SimInstant};

use crate::geometry::CockpitScene;
use crate::pick::{HitTarget, PickDetail, Ray};
use crate::pose::PoseBuffer;

mod contacts;
mod event;
mod press;
mod push;
mod steps;

pub use event::PointerEvent;
use press::{anchor_of, apply_control_press, apply_guard_press, detent_click_target};
use push::Push;
use steps::{
    CockpitWork, apply_drag, apply_wheel, has_a_spring, places_match, way, work_action, work_all,
};

#[derive(Debug, Clone, Copy)]
struct ActiveHold {
    detail: PickDetail,
    is_guard: bool,
    used: bool,
    button_press: bool,
    momentary_press: bool,
    has_spring: bool,
    toggled_guard_open: bool,
    start_guard_open: bool,
    drag_px: f64,
    dragged: bool,
    start_value: f64,
    start_detent: u8,
    expected_at: Place,
    push: Push,
}

/// Stateful gesture interpreter turning pointer events into [`CrewAction::WorkControl`].
///
/// Deterministic and clock-free: identical event sequences over identical cockpit states
/// produce identical action lists. Tracks multiple independent hands, spring-shut guards
/// held open against their spring, and foreseen positions while a simulation instant has not
/// yet advanced.
#[derive(Debug, Clone, Default)]
pub struct PointerSession {
    hands: BTreeMap<u64, ActiveHold>,
    held_open: BTreeSet<ControlId>,
    ahead: Option<(SimInstant, Positions)>,
}

impl PointerSession {
    /// Whether any hand is currently held down.
    #[must_use]
    pub fn is_holding(&self) -> bool {
        !self.hands.is_empty()
    }

    /// Whether `hand` is currently held down.
    #[must_use]
    pub fn is_holding_hand(&self, hand: u64) -> bool {
        self.hands.contains_key(&hand)
    }

    /// The held control to display, preferring a non-guard hold over a guard hold.
    #[must_use]
    pub fn active_control(&self) -> Option<(ControlId, HitTarget)> {
        self.hands
            .values()
            .find(|h| !h.is_guard)
            .map(|h| (h.detail.hit.control, HitTarget::Control))
            .or_else(|| {
                let h = self.hands.values().next()?;
                Some((h.detail.hit.control, HitTarget::Guard))
            })
    }

    /// Drops active holds, open guards, and foreseen positions without emitting actions.
    pub fn clear(&mut self) {
        self.hands.clear();
        self.held_open.clear();
        self.ahead = None;
    }

    /// Whether any spring-shut guard is currently held open by this session.
    #[must_use]
    pub fn has_held_guards(&self) -> bool {
        !self.held_open.is_empty()
    }

    /// Drops foreseen positions once `now` advances past the instant they were asked at.
    pub fn update(&mut self, now: SimInstant) {
        self.ahead = self.ahead.take().filter(|(asked, _)| *asked == now);
    }

    /// Positions to display at `now`: foreseen positions while the instant has not advanced
    /// past the last emitted action, or `positions` otherwise.
    #[must_use]
    pub fn shown<'a>(&'a self, positions: &'a Positions, now: SimInstant) -> &'a Positions {
        match &self.ahead {
            Some((asked, ahead)) if *asked == now => ahead,
            _ => positions,
        }
    }

    fn commit_ahead(&mut self, now: SimInstant, ahead: Positions, emitted: bool) {
        if emitted {
            self.ahead = Some((now, ahead));
        }
    }

    /// Cancels every active hold and shuts every guard held open against its spring (for
    /// example on window blur or focus loss), emitting one `Release` per affected control.
    pub fn cancel(&mut self, cockpit: &Cockpit) -> Vec<CrewAction> {
        let mut loose = std::mem::take(&mut self.held_open);
        for hold in self.hands.values() {
            if hold.has_spring {
                loose.insert(hold.detail.hit.control);
            }
            loose.extend(hold.push.held_in());
        }
        self.hands.clear();
        self.ahead = self.ahead.take().and_then(|(asked, mut ahead)| {
            let mut releases = loose
                .iter()
                .map(|id| cockpit.work(&mut ahead, *id, ControlWork::Release).is_ok());
            releases.all(|ok| ok).then_some((asked, ahead))
        });
        loose
            .into_iter()
            .map(|id| work_action(id, ControlWork::Release))
            .collect()
    }

    /// Processes `event` at `now` against `cockpit` and the live `scene`/`poses`, returning
    /// only actions accepted by `cockpit.work` for forwarding to [`sim_core::CrewStationPort`].
    #[allow(clippy::too_many_arguments)]
    pub fn handle(
        &mut self,
        event: PointerEvent,
        now: SimInstant,
        cockpit: &Cockpit,
        scene: &CockpitScene,
        positions: &Positions,
        poses: &PoseBuffer,
    ) -> Vec<CrewAction> {
        self.update(now);
        match event {
            PointerEvent::Press { hand, ray } => {
                self.on_press(hand, ray, false, now, cockpit, scene, positions, poses)
            }
            PointerEvent::GuardPress { hand, ray } => {
                self.on_press(hand, ray, true, now, cockpit, scene, positions, poses)
            }
            PointerEvent::Drag { hand, delta_px } => {
                self.on_drag(hand, delta_px, now, cockpit, positions)
            }
            PointerEvent::Release { hand } => {
                self.on_release(hand, true, now, cockpit, scene, positions, poses)
            }
            PointerEvent::Cancel { hand } => {
                self.on_release(hand, false, now, cockpit, scene, positions, poses)
            }
            PointerEvent::Wheel { ray, steps } => {
                self.on_wheel(ray, steps, now, cockpit, scene, positions, poses)
            }
        }
    }

    fn used_guard(&mut self, id: ControlId) {
        for hold in self.hands.values_mut() {
            if hold.detail.hit.control == id && hold.is_guard {
                hold.used = true;
            }
        }
    }

    fn other_hand_on(&self, id: ControlId, guard_wanted: bool) -> bool {
        self.hands
            .values()
            .any(|h| h.detail.hit.control == id && h.is_guard == guard_wanted)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_press(
        &mut self,
        hand: u64,
        ray: Ray,
        force_guard: bool,
        now: SimInstant,
        cockpit: &Cockpit,
        scene: &CockpitScene,
        positions: &Positions,
        poses: &PoseBuffer,
    ) -> Vec<CrewAction> {
        let mut out = self.on_release(hand, false, now, cockpit, scene, positions, poses);
        let cur = self.shown(positions, now);
        let Some(detail) = scene.pick_detail(ray, cur, poses) else {
            return out;
        };
        let id = detail.hit.control;
        let (Some(ctrl), Some(standing)) = (cockpit.control(id), cur.standing(id)) else {
            return out;
        };
        let mut ahead = cur.clone();
        let mut inv = CockpitWork {
            cockpit,
            ahead: &mut ahead,
        };
        let before_len = out.len();
        let is_guard = force_guard || detail.hit.target == HitTarget::Guard;
        let mut push = Push::begun(scene, &detail, is_guard, now);
        let outcome = if is_guard {
            if ctrl.guard.is_none() {
                return out;
            }
            apply_guard_press(id, ctrl, &mut inv, &mut out)
        } else if let Some(pair) = scene
            .controls
            .get(detail.ctrl_idx)
            .and_then(|c| c.pair.as_ref())
        {
            if self.other_hand_on(id, false) || !contacts::close(pair, &detail, &mut inv, &mut out)
            {
                return out;
            }
            push = Push::In(pair.button);
            contacts::held()
        } else {
            self.used_guard(id);
            apply_control_press(ctrl, scene, &detail, poses, &mut inv, &mut out)
        };
        let after = ahead.standing(id).unwrap_or(standing);
        if outcome.is_guard && after.guard_open && ctrl.guard.is_some_and(|g| g.kind.springs_shut())
        {
            self.held_open.insert(id);
        }
        let (start_detent, start_value) = anchor_of(after.at);
        self.commit_ahead(now, ahead, out.len() > before_len);
        self.hands.insert(
            hand,
            ActiveHold {
                detail,
                is_guard: outcome.is_guard,
                used: false,
                button_press: outcome.button_press,
                momentary_press: outcome.momentary_press,
                has_spring: has_a_spring(ctrl),
                toggled_guard_open: outcome.toggled_guard_open,
                start_guard_open: standing.guard_open,
                drag_px: 0.0,
                dragged: false,
                start_value,
                start_detent,
                expected_at: after.at,
                push,
            },
        );
        out
    }

    fn on_drag(
        &mut self,
        hand: u64,
        delta_px: [f64; 2],
        now: SimInstant,
        cockpit: &Cockpit,
        positions: &Positions,
    ) -> Vec<CrewAction> {
        let cur_standing = self
            .hands
            .get(&hand)
            .and_then(|h| self.shown(positions, now).standing(h.detail.hit.control));
        let mut ahead = self.shown(positions, now).clone();
        let Some(hold) = self.hands.get_mut(&hand) else {
            return Vec::new();
        };
        if hold.is_guard || hold.momentary_press || hold.button_press {
            return Vec::new();
        }
        let id = hold.detail.hit.control;
        let (Some(ctrl), Some(standing)) = (cockpit.control(id), cur_standing) else {
            return Vec::new();
        };
        if !places_match(hold.expected_at, standing.at) {
            reanchor(hold, standing.at);
        }
        let [dx, dy] = delta_px;
        let delta = if hold.detail.increases_down {
            dx + dy
        } else {
            dx - dy
        };
        if !delta.is_finite() {
            return Vec::new();
        }
        hold.drag_px += delta;
        hold.dragged |= hold.drag_px.abs() >= 4.0;
        let mut inv = CockpitWork {
            cockpit,
            ahead: &mut ahead,
        };
        let mut out = Vec::new();
        let all_ok = apply_drag(
            hold.start_detent,
            hold.start_value,
            hold.drag_px,
            id,
            ctrl,
            standing.at,
            &mut inv,
            &mut out,
        );
        if let Some(after) = ahead.standing(id) {
            hold.expected_at = after.at;
            if !all_ok {
                reanchor(hold, after.at);
            }
        }
        self.commit_ahead(now, ahead, !out.is_empty());
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn on_release(
        &mut self,
        hand: u64,
        meant: bool,
        now: SimInstant,
        cockpit: &Cockpit,
        scene: &CockpitScene,
        positions: &Positions,
        poses: &PoseBuffer,
    ) -> Vec<CrewAction> {
        let Some(hold) = self.hands.remove(&hand) else {
            return Vec::new();
        };
        let id = hold.detail.hit.control;
        let cur = self.shown(positions, now);
        let (Some(ctrl), Some(standing)) = (cockpit.control(id), cur.standing(id)) else {
            return Vec::new();
        };
        let mut ahead = cur.clone();
        let mut inv = CockpitWork {
            cockpit,
            ahead: &mut ahead,
        };
        let mut out = Vec::new();
        if hold.is_guard {
            self.finish_guard_release(hold, ctrl, meant, &mut inv, &mut out);
            self.commit_ahead(now, ahead, !out.is_empty());
            return out;
        }
        if meant
            && !hold.dragged
            && !hold.button_press
            && !hold.momentary_press
            && let Place::Detent(now_det) = standing.at
            && let Some(next) = detent_click_target(ctrl, scene, &hold.detail, now_det, poses)
        {
            let _ = work_all(&id, &mut inv, way(now_det, next), &mut out);
        }
        hold.push.finish(meant && !hold.dragged, &mut inv, &mut out);
        self.finish_spring_release(id, ctrl, &mut inv, &mut out);
        self.commit_ahead(now, ahead, !out.is_empty());
        out
    }

    fn finish_guard_release(
        &mut self,
        hold: ActiveHold,
        ctrl: &Control,
        meant: bool,
        inv: &mut CockpitWork<'_>,
        out: &mut Vec<CrewAction>,
    ) {
        let id = hold.detail.hit.control;
        let springs = ctrl.guard.is_some_and(|g| g.kind.springs_shut());
        if !springs {
            if meant && !hold.dragged {
                let next_open = !hold.start_guard_open;
                let _ = work_all(&id, inv, [ControlWork::Guard { open: next_open }], out);
            }
            return;
        }
        if meant && !hold.used && !hold.dragged {
            if hold.start_guard_open && !hold.toggled_guard_open {
                let _ = work_all(&id, inv, [ControlWork::Guard { open: false }], out);
                self.held_open.remove(&id);
            }
            return;
        }
        self.finish_spring_release(id, ctrl, inv, out);
    }

    fn finish_spring_release(
        &mut self,
        id: ControlId,
        ctrl: &Control,
        inv: &mut CockpitWork<'_>,
        out: &mut Vec<CrewAction>,
    ) {
        let on_guard = self.other_hand_on(id, true);
        let on_control = self.other_hand_on(id, false);
        if on_control || !has_a_spring(ctrl) {
            return;
        }
        let guard_open = inv.ahead.standing(id).is_some_and(|s| s.guard_open);
        let released = work_all(&id, inv, [ControlWork::Release], out);
        let springs = ctrl.guard.is_some_and(|g| g.kind.springs_shut());
        if released && on_guard && springs && guard_open {
            if !work_all(&id, inv, [ControlWork::Guard { open: true }], out) {
                self.held_open.remove(&id);
            }
        } else {
            self.held_open.remove(&id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_wheel(
        &mut self,
        ray: Ray,
        steps: i32,
        now: SimInstant,
        cockpit: &Cockpit,
        scene: &CockpitScene,
        positions: &Positions,
        poses: &PoseBuffer,
    ) -> Vec<CrewAction> {
        if steps == 0 {
            return Vec::new();
        }
        let cur = self.shown(positions, now);
        let Some(detail) = scene.pick_detail(ray, cur, poses) else {
            return Vec::new();
        };
        let hit = detail.hit;
        let id = hit.control;
        let (Some(ctrl), Some(standing)) = (cockpit.control(id), cur.standing(id)) else {
            return Vec::new();
        };
        let mut ahead = cur.clone();
        let mut inv = CockpitWork {
            cockpit,
            ahead: &mut ahead,
        };
        let mut out = Vec::new();
        if hit.target == HitTarget::Guard {
            let open = steps > 0;
            if standing.guard_open != open {
                let _ = work_all(&id, &mut inv, [ControlWork::Guard { open }], &mut out);
            }
            self.commit_ahead(now, ahead, !out.is_empty());
            return out;
        }
        // Guards retain their own opening direction. This sign belongs
        // only to the motion of the hand on the underlying control.
        let steps = if detail.increases_down {
            steps.saturating_neg()
        } else {
            steps
        };
        apply_wheel(id, ctrl, standing.at, steps, &mut inv, &mut out);
        if !out.is_empty() && self.held_open.contains(&id) && !self.other_hand_on(id, true) {
            let _ = work_all(&id, &mut inv, [ControlWork::Release], &mut out);
            self.held_open.remove(&id);
        }
        self.commit_ahead(now, ahead, !out.is_empty());
        out
    }
}

fn reanchor(hold: &mut ActiveHold, place: Place) {
    let (det, val) = anchor_of(place);
    hold.start_detent = det;
    hold.start_value = val;
    hold.drag_px = 0.0;
    hold.expected_at = place;
}
