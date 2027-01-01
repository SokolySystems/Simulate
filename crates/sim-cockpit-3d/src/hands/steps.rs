//! Pure step, detent-path, mark-catch, and hit-side calculations for pointer gestures.

use glam::{DMat4, DVec3};
use sim_aircraft_systems::{
    Control, ControlId, Keeps, Place, Positions, Refused, Role, Standing, Travel,
};
use sim_core::{ControlWork, CrewAction};

use crate::geometry::{CockpitScene, MotionAxis, TravelMap};
use crate::pick::PickDetail;
use crate::pose::PoseBuffer;

/// Fraction of a continuous range stepped per wheel notch.
const WHEEL_RANGE_FRACTION: f64 = 1.0 / 20.0;
/// Pixels of drag corresponding to a full range sweep or full detent span.
const DRAG_FULL_SPAN_PX: f64 = 160.0;
/// Pixels of drag per detent step on discrete controls.
const DRAG_DETENT_PX: f64 = 28.0;
/// Pixels of drag per step of a knob without ends, which is turned many at a time.
const DRAG_STEP_PX: f64 = 12.0;

pub(super) fn work_action(control: ControlId, work: ControlWork) -> CrewAction {
    CrewAction::WorkControl {
        panel_id: control.panel,
        control_id: control.control,
        work,
    }
}

/// Every intermediate detent from `from` to `to`, one after the other.
pub(super) fn way(from: u8, to: u8) -> Vec<ControlWork> {
    if from < to {
        (from..to)
            .map(|place| ControlWork::ToDetent(place.saturating_add(1)))
            .collect()
    } else {
        (to..from).rev().map(ControlWork::ToDetent).collect()
    }
}

/// The detent a push on a button puts it to: the first that springs back, or else the next
/// (wrapping around for latching multi-place buttons).
pub(super) fn pushed(control: &Control, now: u8) -> u8 {
    let Travel::Detents { places, .. } = &control.travel else {
        return now;
    };
    let held = places.iter().position(|place| place.springs_back);
    let next = usize::from(now).wrapping_add(1);
    let to = held.unwrap_or(if next < places.len() { next } else { 0 });
    u8::try_from(to).unwrap_or(now)
}

/// One wheel notch along a continuous range, stopping at any intermediate mark.
pub(super) fn step_range(ctrl: &Control, now: f64, up: bool) -> Option<f64> {
    let Travel::Range {
        least, most, marks, ..
    } = &ctrl.travel
    else {
        return None;
    };
    // A slotted flap gate with named stops at both ends advances one catch per
    // notch. Continuous drag and other marked ranges keep their intermediate travel.
    let marked = |x: f64| marks.iter().any(|m| (m.at - x).abs() <= m.catch);
    if ctrl.role == Some(Role::FlapLever) && marked(*least) && marked(*most) {
        return if up {
            marks
                .iter()
                .filter(|m| m.at - m.catch > now)
                .map(|m| m.at)
                .reduce(f64::min)
        } else {
            marks
                .iter()
                .filter(|m| m.at + m.catch < now)
                .map(|m| m.at)
                .reduce(f64::max)
        };
    }
    let step = (most - least) * WHEEL_RANGE_FRACTION;
    let raw = if up { now + step } else { now - step }.clamp(*least, *most);
    let to = if up {
        marks
            .iter()
            .map(|m| m.at)
            .filter(|&at| now < at && at < raw)
            .fold(raw, f64::min)
    } else {
        marks
            .iter()
            .map(|m| m.at)
            .filter(|&at| raw < at && at < now)
            .fold(raw, f64::max)
    };
    (to != now).then_some(to)
}

/// Clamps `value` to the control range and snaps to any mark within its catch window.
pub(super) fn catch_mark(ctrl: &Control, value: f64) -> f64 {
    let Travel::Range {
        least, most, marks, ..
    } = &ctrl.travel
    else {
        return value;
    };
    let clamped = value.clamp(*least, *most);
    marks
        .iter()
        .find(|m| (clamped - m.at).abs() <= m.catch)
        .map_or(clamped, |m| m.at)
}

/// The nearest a range control can move up to a shut guard that blocks crossing a line.
pub(super) fn against_the_guard(control: &Control, standing: Standing) -> Option<f64> {
    let Keeps::Crossing(line) = control.guard?.keeps else {
        return None;
    };
    match (&control.travel, standing.at) {
        (Travel::Range { least, most, .. }, Place::At(now)) => {
            let stop = if now < line {
                line - (most - least) * 1e-6
            } else {
                line
            };
            (*least <= stop && stop <= *most).then_some(stop)
        }
        _ => None,
    }
}

/// Whether the control returns by itself when released (a spring guard or momentary detent).
pub(super) fn has_a_spring(control: &Control) -> bool {
    let guard = control.guard.is_some_and(|guard| guard.kind.springs_shut());
    let places = match &control.travel {
        Travel::Detents { places, .. } => places.iter().any(|place| place.springs_back),
        Travel::Fixed | Travel::Range { .. } | Travel::Endless => false,
    };
    guard || places
}

/// Whether two [`Place`] values agree within floating-point tolerance for ranges.
pub(super) fn places_match(expected: Place, actual: Place) -> bool {
    match (expected, actual) {
        (Place::Detent(a), Place::Detent(b)) => a == b,
        (Place::Turned(a), Place::Turned(b)) => a == b,
        (Place::At(a), Place::At(b)) => (a - b).abs() <= 1e-9,
        (Place::Fixed, Place::Fixed) => true,
        _ => false,
    }
}

/// Applies `works` in order against a scratch copy `ahead`, emitting only accepted actions.
/// A range lever refused by a shut crossing guard advances up to the guard stop.
pub(super) fn work_all(
    cockpit: &ControlId,
    inv: &mut CockpitWork<'_>,
    works: impl IntoIterator<Item = ControlWork>,
    out: &mut Vec<CrewAction>,
) -> bool {
    let mut all_ok = true;
    for work in works {
        let mut ahead_copy = inv.ahead.clone();
        match inv.cockpit.work(&mut ahead_copy, *cockpit, work) {
            Ok(()) => {
                *inv.ahead = ahead_copy;
                out.push(work_action(*cockpit, work));
            }
            Err(Refused::GuardShut) if matches!(work, ControlWork::To(_)) => {
                all_ok = false;
                if let (Some(ctrl), Some(standing)) =
                    (inv.cockpit.control(*cockpit), inv.ahead.standing(*cockpit))
                    && let Some(stop) = against_the_guard(ctrl, standing)
                    && !places_match(standing.at, Place::At(stop))
                    && inv
                        .cockpit
                        .work(&mut ahead_copy, *cockpit, ControlWork::To(stop))
                        .is_ok()
                {
                    *inv.ahead = ahead_copy;
                    out.push(work_action(*cockpit, ControlWork::To(stop)));
                }
                break;
            }
            Err(_) => {
                all_ok = false;
                break;
            }
        }
    }
    all_ok
}

pub(super) struct CockpitWork<'a> {
    pub(super) cockpit: &'a sim_aircraft_systems::Cockpit,
    pub(super) ahead: &'a mut Positions,
}

/// Steps one detent up or down without wrapping at either end.
pub(super) fn step_detent_one(ctrl: &Control, now: u8, up: bool) -> Option<u8> {
    let Travel::Detents { places, .. } = &ctrl.travel else {
        return None;
    };
    let to = if up {
        now.checked_add(1)
    } else {
        now.checked_sub(1)
    };
    to.filter(|&idx| usize::from(idx) < places.len())
}

/// Steps a discrete control by wheel notches, emitting every intermediate detent and
/// stopping before any detent that springs back.
pub(super) fn wheel_detent_way(ctrl: &Control, now: u8, steps: i32) -> Vec<ControlWork> {
    let Travel::Detents { places, .. } = &ctrl.travel else {
        return Vec::new();
    };
    if places.is_empty() || steps == 0 {
        return Vec::new();
    }
    let dir: i32 = if steps > 0 { 1 } else { -1 };
    let mut cur = i32::from(now);
    let max_idx = i32::try_from(places.len().saturating_sub(1)).unwrap_or(0);
    for _ in 0..steps.unsigned_abs() {
        let next = cur + dir;
        if next < 0 || next > max_idx {
            break;
        }
        let is_momentary = usize::try_from(next)
            .ok()
            .and_then(|i| places.get(i))
            .is_some_and(|p| p.springs_back);
        if is_momentary {
            break;
        }
        cur = next;
    }
    u8::try_from(cur).map_or_else(|_| Vec::new(), |target| way(now, target))
}

/// Derives whether a hit on a detent control lies on the side that moves toward the next
/// detent (`Some(true)`), the previous detent (`Some(false)`), or at dead centre (`None`).
pub(super) fn click_side_up(
    scene: &CockpitScene,
    detail: &PickDetail,
    now_detent: u8,
    poses: &PoseBuffer,
) -> Option<bool> {
    let ctrl = scene.controls.get(detail.ctrl_idx)?;
    let touch = ctrl.touches.get(detail.touch_idx?)?;
    let motion_slot = touch.motion_slot?;
    let motion = scene.motions.get(motion_slot)?;
    let TravelMap::Detents(values) = &motion.travel else {
        return None;
    };
    let sign = travel_direction_sign(values, now_detent)?;
    let parent_xf = poses
        .control_parent_transforms
        .get(detail.ctrl_idx)
        .copied()
        .unwrap_or(DMat4::IDENTITY);
    let guard_local = poses
        .guard_transforms
        .get(detail.ctrl_idx)
        .copied()
        .unwrap_or(DMat4::IDENTITY);
    let base_xf = poses
        .motion_transforms
        .get(motion_slot)
        .copied()
        .unwrap_or(parent_xf);
    let world = if touch.shares_guard {
        base_xf * guard_local
    } else {
        base_xf
    };
    let side = match motion.axis {
        MotionAxis::Slide { axis, .. } => {
            let p_local = world.inverse().transform_point3(detail.hit.point);
            (p_local - touch.obb.centre).dot(axis * sign)
        }
        MotionAxis::Turn { origin, axis } => {
            // A thumb loads the face; a deep case can put the box centre on
            // the pin or even behind it. Other levers move about their own pin.
            let radial = if touch.rocker {
                let [_, _, out] = touch.obb.axes;
                out
            } else {
                touch.obb.centre - origin
            };
            let tangent = axis.cross(radial);
            if tangent.length_squared() > 1e-10 {
                let p_local = world.inverse().transform_point3(detail.hit.point);
                (p_local - touch.obb.centre).dot(tangent * sign)
            } else {
                let panel_xf = if touch.shares_guard {
                    parent_xf * guard_local
                } else {
                    parent_xf
                };
                let p_panel = panel_xf.inverse().transform_point3(detail.hit.point);
                let ref_up = if axis.dot(DVec3::Z).abs() < 0.9 {
                    DVec3::Z
                } else {
                    DVec3::Y
                };
                let twelve = (ref_up - axis * axis.dot(ref_up)).normalize_or_zero();
                let v_up = (axis * sign).cross(twelve);
                (p_panel - touch.obb.centre).dot(v_up)
            }
        }
    };
    if side > 1e-9 {
        Some(true)
    } else if side < -1e-9 {
        Some(false)
    } else {
        None
    }
}

fn travel_direction_sign(values: &[f64], now_detent: u8) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let i = usize::from(now_detent);
    let dt = if i.wrapping_add(1) < values.len() {
        values
            .get(i.wrapping_add(1))
            .zip(values.get(i))
            .map(|(a, b)| a - b)
    } else if i > 0 {
        values
            .get(i)
            .zip(values.get(i.saturating_sub(1)))
            .map(|(a, b)| a - b)
    } else {
        values.last().zip(values.first()).map(|(a, b)| a - b)
    }?;
    (dt.abs() > 1e-12).then_some(dt.signum())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_drag(
    start_detent: u8,
    start_value: f64,
    drag_px: f64,
    id: ControlId,
    ctrl: &Control,
    at: Place,
    inv: &mut CockpitWork<'_>,
    out: &mut Vec<CrewAction>,
) -> bool {
    match (&ctrl.travel, at) {
        (Travel::Range { least, most, .. }, Place::At(now_val)) => {
            let raw = start_value + (drag_px / DRAG_FULL_SPAN_PX) * (most - least);
            let snapped = catch_mark(ctrl, raw);
            if (snapped - now_val).abs() > 1e-9 {
                return work_all(&id, inv, [ControlWork::To(snapped)], out);
            }
        }
        (Travel::Detents { places, .. }, Place::Detent(now_det)) => {
            let steps = (drag_px / DRAG_DETENT_PX).round() as i32;
            let max_idx = i32::try_from(places.len().saturating_sub(1)).unwrap_or(0);
            let target = (i32::from(start_detent) + steps).clamp(0, max_idx);
            if let Ok(det) = u8::try_from(target)
                && det != now_det
            {
                return work_all(&id, inv, way(now_det, det), out);
            }
        }
        (Travel::Endless, Place::Turned(now)) => {
            let target = start_value + (drag_px / DRAG_STEP_PX).round();
            let steps = (target - f64::from(now)) as i32;
            if steps != 0 {
                return work_all(&id, inv, [ControlWork::Turn(steps)], out);
            }
        }
        _ => {}
    }
    true
}

pub(super) fn apply_wheel(
    id: ControlId,
    ctrl: &Control,
    at: Place,
    steps: i32,
    inv: &mut CockpitWork<'_>,
    out: &mut Vec<CrewAction>,
) {
    match (&ctrl.travel, at) {
        (Travel::Detents { .. }, Place::Detent(now_det)) => {
            let _ = work_all(&id, inv, wheel_detent_way(ctrl, now_det, steps), out);
        }
        (Travel::Range { .. }, Place::At(now_val)) => {
            let mut cur_val = now_val;
            let up = steps > 0;
            let mut seq = Vec::new();
            for _ in 0..steps.unsigned_abs() {
                let Some(next) = step_range(ctrl, cur_val, up) else {
                    break;
                };
                cur_val = next;
                seq.push(ControlWork::To(cur_val));
            }
            let _ = work_all(&id, inv, seq, out);
        }
        (Travel::Endless, Place::Turned(_)) => {
            let _ = work_all(&id, inv, [ControlWork::Turn(steps)], out);
        }
        _ => {}
    }
}
