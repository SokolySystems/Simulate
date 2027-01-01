//! Allocation-free ray-OBB picking against live transformed cockpit controls and guards.

use glam::{DMat4, DVec3};
use sim_aircraft_systems::{ControlId, Positions};

use crate::geometry::{CockpitScene, Obb};
use crate::pose::PoseBuffer;

/// Tolerance when checking whether a smaller touch box lies inside an enclosing parent box.
const NEST_EPS_M: f64 = 1e-4;
/// Volume ratio required for a nested box to take priority over an enclosing box.
const NEST_VOLUME_RATIO: f64 = 0.99;
/// Inline candidate capacity before spilling to the heap on unusually crowded rays.
const MAX_STACK_HITS: usize = 64;

/// A ray in the USD airframe rest coordinate frame (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    /// Ray origin in airframe coordinates.
    pub origin: DVec3,
    /// Ray direction (need not be unit length; normalized before testing).
    pub direction: DVec3,
}

/// Which part of a control was intersected by a ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    /// The control's own handle, bat, cap, knob, wheel, or button.
    Control,
    /// A physical cover or wire guard over the control.
    Guard,
}

/// The winning intersection from [`CockpitScene::pick`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickHit {
    /// Control identifier in the cockpit inventory.
    pub control: ControlId,
    /// Whether the ray hit the control or its physical guard.
    pub target: HitTarget,
    /// Distance along the normalized ray to the entry point, metres.
    pub distance_m: f64,
    /// Hit point in airframe rest coordinates, metres.
    pub point: DVec3,
}

/// Detailed pick outcome including internal scene indices for geometry-aware gestures.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PickDetail {
    pub(crate) hit: PickHit,
    pub(crate) increases_down: bool,
    pub(crate) ctrl_idx: usize,
    pub(crate) touch_idx: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    control: ControlId,
    target: HitTarget,
    ctrl_idx: usize,
    touch_idx: Option<usize>,
    t_enter: f64,
    t_exit: f64,
    volume: f64,
}

struct HitCollector {
    stack: [Option<Candidate>; MAX_STACK_HITS],
    stack_len: usize,
    overflow: Vec<Candidate>,
}

impl HitCollector {
    fn new() -> Self {
        Self {
            stack: [None; MAX_STACK_HITS],
            stack_len: 0,
            overflow: Vec::new(),
        }
    }

    fn push(&mut self, cand: Candidate) {
        if let Some(slot) = self.stack.get_mut(self.stack_len) {
            *slot = Some(cand);
            self.stack_len = self.stack_len.wrapping_add(1);
        } else {
            self.overflow.push(cand);
        }
    }

    fn iter(&self) -> impl Iterator<Item = Candidate> + '_ {
        self.stack
            .iter()
            .take(self.stack_len)
            .copied()
            .flatten()
            .chain(self.overflow.iter().copied())
    }

    fn select_winner(&self) -> Option<Candidate> {
        let mut best: Option<Candidate> = None;
        for cand in self.iter() {
            if self.iter().any(|other| encloses(cand, other)) {
                continue;
            }
            best = match best {
                None => Some(cand),
                Some(prev) if cmp_candidate(&cand, &prev).is_lt() => Some(cand),
                Some(prev) => Some(prev),
            };
        }
        best
    }
}

/// Slab intersection against an OBB transformed by a rigid matrix `world`.
fn ray_obb(origin: DVec3, dir: DVec3, obb: Obb, world: DMat4) -> Option<(f64, f64)> {
    let centre = world.transform_point3(obb.centre);
    let delta = centre - origin;
    let mut t_min = 0.0_f64;
    let mut t_max = f64::INFINITY;
    for (&axis_local, half) in obb.axes.iter().zip(obb.half.to_array()) {
        let axis = world.transform_vector3(axis_local).normalize_or_zero();
        let e = axis.dot(delta);
        let f = axis.dot(dir);
        if f.abs() > 1e-12 {
            let mut t1 = (e - half) / f;
            let mut t2 = (e + half) / f;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        } else if -e - half > 0.0 || -e + half < 0.0 {
            return None;
        }
    }
    (t_max >= 0.0).then_some((t_min, t_max))
}

fn encloses(outer: Candidate, inner: Candidate) -> bool {
    (inner.control != outer.control || inner.target != outer.target)
        && inner.t_enter >= outer.t_enter - NEST_EPS_M
        && inner.t_enter < outer.t_exit - NEST_EPS_M
        && inner.volume < outer.volume * NEST_VOLUME_RATIO
}

const fn target_rank(target: HitTarget) -> u8 {
    match target {
        HitTarget::Guard => 0,
        HitTarget::Control => 1,
    }
}

fn cmp_candidate(a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
    a.t_enter
        .total_cmp(&b.t_enter)
        .then_with(|| a.volume.total_cmp(&b.volume))
        .then_with(|| target_rank(a.target).cmp(&target_rank(b.target)))
        .then_with(|| a.control.cmp(&b.control))
}

impl CockpitScene {
    /// Picks the nearest visible control or guard along `ray` using live poses in `poses`.
    ///
    /// A closed cover or wire guard hides its underlying switch and returns
    /// [`HitTarget::Guard`]. Every intersected box is collected first; any box that encloses
    /// a strictly smaller hit along the ray (different control or target) is excluded, and
    /// among the surviving candidates the nearest one wins (ties break by smaller volume,
    /// guard before control, then [`ControlId`]). The result does not depend on control
    /// ordering. Performs no heap allocations unless more than 64 boxes intersect one ray.
    #[must_use]
    pub fn pick(&self, ray: Ray, positions: &Positions, poses: &PoseBuffer) -> Option<PickHit> {
        self.pick_detail(ray, positions, poses).map(|d| d.hit)
    }

    pub(crate) fn pick_detail(
        &self,
        ray: Ray,
        positions: &Positions,
        poses: &PoseBuffer,
    ) -> Option<PickDetail> {
        if !ray.origin.is_finite() || !ray.direction.is_finite() {
            return None;
        }
        let len_sq = ray.direction.length_squared();
        if len_sq <= 1e-18 {
            return None;
        }
        let dir = ray.direction / len_sq.sqrt();
        let mut hits = HitCollector::new();

        for (ctrl_idx, ctrl) in self.controls.iter().enumerate() {
            if poses.flight_controls_hidden && ctrl.on_flight_controls {
                continue;
            }
            let Some(standing) = positions.standing(ctrl.id) else {
                continue;
            };
            let parent_xf = poses
                .control_parent_transforms
                .get(ctrl_idx)
                .copied()
                .unwrap_or(DMat4::IDENTITY);
            let guard_local = poses
                .guard_transforms
                .get(ctrl_idx)
                .copied()
                .unwrap_or(DMat4::IDENTITY);

            if test_guard(
                ctrl_idx,
                ctrl,
                standing.guard_open,
                ray.origin,
                dir,
                parent_xf * guard_local,
                &mut hits,
            ) {
                continue;
            }
            test_touches(
                ctrl_idx,
                ctrl,
                ray.origin,
                dir,
                parent_xf,
                guard_local,
                poses,
                &mut hits,
            );
        }

        let hit = hits.select_winner()?;
        Some(PickDetail {
            increases_down: self.controls.get(hit.ctrl_idx)?.increases_down,
            hit: PickHit {
                control: hit.control,
                target: hit.target,
                distance_m: hit.t_enter,
                point: ray.origin + dir * hit.t_enter,
            },
            ctrl_idx: hit.ctrl_idx,
            touch_idx: hit.touch_idx,
        })
    }
}

/// Tests a control's guard touch box; returns `true` when a shut guard blocks the switch.
fn test_guard(
    ctrl_idx: usize,
    ctrl: &crate::geometry::CompiledControl,
    guard_open: bool,
    origin: DVec3,
    dir: DVec3,
    world: DMat4,
    hits: &mut HitCollector,
) -> bool {
    let Some(guard) = &ctrl.guard else {
        return false;
    };
    if (!guard.shares_control_prims || guard.blocks_when_shut)
        && let Some(obb) = guard.touch
        && let Some((t_enter, t_exit)) = ray_obb(origin, dir, obb, world)
    {
        hits.push(Candidate {
            control: ctrl.id,
            target: HitTarget::Guard,
            ctrl_idx,
            touch_idx: None,
            t_enter,
            t_exit,
            volume: obb.volume,
        });
    }
    guard.blocks_when_shut && !guard_open
}

#[allow(clippy::too_many_arguments)]
fn test_touches(
    ctrl_idx: usize,
    ctrl: &crate::geometry::CompiledControl,
    origin: DVec3,
    dir: DVec3,
    parent_xf: DMat4,
    guard_local: DMat4,
    poses: &PoseBuffer,
    hits: &mut HitCollector,
) {
    for (touch_idx, touch) in ctrl.touches.iter().enumerate() {
        let base_xf = touch
            .motion_slot
            .and_then(|slot| poses.motion_transforms.get(slot).copied())
            .unwrap_or(parent_xf);
        let world = if touch.shares_guard {
            base_xf * guard_local
        } else {
            base_xf
        };
        if let Some((t_enter, t_exit)) = ray_obb(origin, dir, touch.obb, world) {
            hits.push(Candidate {
                control: ctrl.id,
                target: HitTarget::Control,
                ctrl_idx,
                touch_idx: Some(touch_idx),
                t_enter,
                t_exit,
                volume: touch.obb.volume,
            });
        }
    }
}
