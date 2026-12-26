//! 3D cockpit interaction in the window: ray casting, pointer/wheel/touch gesture
//! dispatch, live pose evaluation, and the hover/active control sign.
//!
//! Aircraft without a validated `cockpit/controls.json` manifest leave `scene = None`
//! and never consume input or override part matrices.

use std::collections::HashMap;

use glam::DMat4;
use sim_cockpit_3d::{
    CockpitScene, PickHit, PointerEvent, PointerSession, PoseBuffer, Ray, control_sign,
};
use sim_core::CrewAction;
use sim_scenario::OperatorViewportMode;
use tracing::debug;
use winit::event::TouchPhase;

use super::FlightApp;
use super::pointer::PointerDrag;
use super::softkeys::Softkeys;
use super::surface_scale::capped_surface_size;

const MOUSE_LEFT_HAND: u64 = 0;
const MOUSE_RIGHT_HAND: u64 = 1;
const TOUCH_HAND_BIT: u64 = 1_u64 << 63;

/// Per-window state for 3D cockpit picking, gesture handling, and pose syncing.
#[derive(Default)]
pub(super) struct Cockpit3dState {
    session: PointerSession,
    poses: PoseBuffer,
    generation: u32,
    discontinuity: u32,
    poses_revision: u64,
    pushed_transforms: Vec<DMat4>,
    hover_sign: Option<String>,
    touch_last: HashMap<u64, [f64; 2]>,
    wheel_accum: f64,
    pub(super) softkeys: Softkeys,
}

impl Cockpit3dState {
    fn reset_for_new_scene(&mut self, generation: u32, discontinuity: u32) {
        self.session.clear();
        self.poses = PoseBuffer::default();
        self.generation = generation;
        self.discontinuity = discontinuity;
        self.pushed_transforms.clear();
        self.poses_revision = self.poses_revision.wrapping_add(1);
        self.hover_sign = None;
        self.touch_last.clear();
        self.wheel_accum = 0.0;
    }
}

impl FlightApp {
    /// Whether the 3D cockpit interaction layer is active this frame.
    fn cockpit_3d_active(&self) -> bool {
        self.cockpit_in_reach()
            && self.flight.cockpit_3d_scene().is_some()
            && self.flight.cockpit_3d_state().is_some()
    }

    /// Whether the crew sits in the drawn cockpit with nothing over it: not while the hub,
    /// the loading card or the flat page of the cockpit lies there.
    pub(super) fn cockpit_in_reach(&self) -> bool {
        if self.esc_menu.is_open() || self.warmup.is_holding() || self.cockpit_page.is_open() {
            return false;
        }
        self.cockpit_rig.as_ref().is_some_and(|rig| {
            rig.supervisor().viewport_mode() == OperatorViewportMode::Cockpit
                && rig.shows_cockpit_interior()
        })
    }

    pub(super) fn cockpit_3d_over_efb(&self, pos: [f64; 2]) -> bool {
        self.efb_chrome()
            .is_some_and(|chrome| chrome.hit(pos, self.surface_size()).is_some())
    }

    fn cockpit_3d_pixel_ratio(&self) -> f64 {
        self.window
            .as_ref()
            .map_or(1.0, |window| {
                let raw = window.inner_size();
                let (_, ratio) = capped_surface_size(
                    [raw.width, raw.height],
                    window.scale_factor(),
                    self.handheld,
                );
                ratio
            })
            .max(0.5)
    }

    fn cockpit_3d_delta_logical(&self, last: [f64; 2], pos: [f64; 2]) -> [f64; 2] {
        let [lx, ly] = last;
        let [px, py] = pos;
        let ratio = self.cockpit_3d_pixel_ratio();
        [(px - lx) / ratio, (py - ly) / ratio]
    }

    pub(super) fn cockpit_3d_ray(&self, cursor_px: [f64; 2]) -> Option<Ray> {
        self.flight
            .cockpit_ray(&self.look, cursor_px, self.surface_size())
    }

    fn submit_cockpit_3d_actions(&mut self, actions: Vec<CrewAction>) {
        for action in actions {
            if !self.flight.work(action) {
                debug!(?action, "3D cockpit action was not queued");
            }
        }
    }

    fn dispatch_cockpit_3d(&mut self, event: PointerEvent) {
        let Some(scene) = self.flight.cockpit_3d_scene().cloned() else {
            return;
        };
        let now = self.flight.now();
        let actions = {
            let Some((cockpit, positions)) = self.flight.cockpit_3d_state() else {
                return;
            };
            let actions = self.cockpit_3d.session.handle(
                event,
                now,
                cockpit,
                &scene,
                &positions,
                &self.cockpit_3d.poses,
            );
            scene.evaluate(
                self.cockpit_3d.session.shown(&positions, now),
                &mut self.cockpit_3d.poses,
            );
            actions
        };
        self.submit_cockpit_3d_actions(actions);
        self.refresh_active_cockpit_3d_sign(&scene);
    }

    fn refresh_active_cockpit_3d_sign(&mut self, scene: &CockpitScene) {
        let over_efb = self.cockpit_3d_over_efb(self.cursor_px);
        let ray = (!over_efb)
            .then(|| self.cockpit_3d_ray(self.cursor_px))
            .flatten();
        let now = self.flight.now();
        let sign = self
            .flight
            .cockpit_3d_state()
            .and_then(|(cockpit, positions)| {
                let shown = self.cockpit_3d.session.shown(&positions, now);
                let target = self.cockpit_3d.session.active_control().or_else(|| {
                    if over_efb {
                        return None;
                    }
                    ray.and_then(|r| scene.pick(r, shown, &self.cockpit_3d.poses))
                        .map(|hit| (hit.control, hit.target))
                })?;
                control_sign(cockpit, shown, target.0, target.1)
            });
        self.cockpit_3d.hover_sign = sign;
    }

    /// Updates the hover/active sign when moving the mouse with no button held.
    pub(super) fn cockpit_3d_hover(&mut self, position: [f64; 2]) {
        if !self.cockpit_3d_active() {
            self.cockpit_3d.hover_sign = None;
            return;
        }
        let over_efb = self.cockpit_3d_over_efb(position);
        let active = self.cockpit_3d.session.active_control();
        if over_efb && active.is_none() {
            self.cockpit_3d.hover_sign = None;
            return;
        }
        let Some(scene) = self.flight.cockpit_3d_scene().cloned() else {
            self.cockpit_3d.hover_sign = None;
            return;
        };
        let ray = active
            .is_none()
            .then(|| self.cockpit_3d_ray(position))
            .flatten();
        let now = self.flight.now();
        let sign = self
            .flight
            .cockpit_3d_state()
            .and_then(|(cockpit, positions)| {
                let shown = self.cockpit_3d.session.shown(&positions, now);
                let target = active.or_else(|| {
                    ray.and_then(|r| scene.pick(r, shown, &self.cockpit_3d.poses))
                        .map(|hit| (hit.control, hit.target))
                })?;
                control_sign(cockpit, shown, target.0, target.1)
            });
        self.cockpit_3d.hover_sign = sign;
    }

    /// How far along `ray` the nearest control or guard is, metres.
    pub(super) fn cockpit_3d_control_m(&self, ray: Ray) -> Option<f64> {
        Some(self.cockpit_3d_pick(ray)?.distance_m)
    }

    /// The panel of the nearest control along `ray`, and how far along it that is, metres.
    pub(super) fn cockpit_3d_unit(&self, ray: Ray) -> Option<(String, f64)> {
        let hit = self.cockpit_3d_pick(ray)?;
        let (cockpit, _) = self.flight.cockpit_3d_state()?;
        let panel = cockpit.panels.get(usize::from(hit.control.panel))?;
        Some((panel.id.clone(), hit.distance_m))
    }

    fn cockpit_3d_pick(&self, ray: Ray) -> Option<PickHit> {
        let scene = self.flight.cockpit_3d_scene()?;
        let (_, positions) = self.flight.cockpit_3d_state()?;
        let shown = self.cockpit_3d.session.shown(&positions, self.flight.now());
        scene.pick(ray, shown, &self.cockpit_3d.poses)
    }

    /// Handles a left mouse press in cockpit view; returns whether a 3D control took it.
    pub(super) fn cockpit_3d_pressed(&mut self) -> bool {
        if !self.cockpit_3d_active() {
            return false;
        }
        let Some(ray) = self.cockpit_3d_ray(self.cursor_px) else {
            return false;
        };
        let event = if self.hub.shift {
            PointerEvent::GuardPress {
                hand: MOUSE_LEFT_HAND,
                ray,
            }
        } else {
            PointerEvent::Press {
                hand: MOUSE_LEFT_HAND,
                ray,
            }
        };
        self.dispatch_cockpit_3d(event);
        if self.cockpit_3d.session.is_holding_hand(MOUSE_LEFT_HAND) {
            self.hub.drag = Some(PointerDrag::Cockpit3d {
                last: self.cursor_px,
            });
            true
        } else {
            false
        }
    }

    /// Handles a left-drag motion while holding a 3D cockpit control.
    pub(super) fn cockpit_3d_dragged(&mut self, last: [f64; 2], position: [f64; 2]) {
        let delta_px = self.cockpit_3d_delta_logical(last, position);
        self.dispatch_cockpit_3d(PointerEvent::Drag {
            hand: MOUSE_LEFT_HAND,
            delta_px,
        });
    }

    /// Releases a held left mouse button from the 3D cockpit session.
    pub(super) fn cockpit_3d_released(&mut self) {
        self.dispatch_cockpit_3d(PointerEvent::Release {
            hand: MOUSE_LEFT_HAND,
        });
    }

    /// Handles a right mouse press as a dedicated guard press on the control under the cursor;
    /// returns whether it holds one.
    pub(super) fn cockpit_3d_guard_pressed(&mut self) -> bool {
        if !self.cockpit_3d_active() || self.cockpit_3d_over_efb(self.cursor_px) {
            return false;
        }
        if let Some(ray) = self.cockpit_3d_ray(self.cursor_px) {
            self.dispatch_cockpit_3d(PointerEvent::GuardPress {
                hand: MOUSE_RIGHT_HAND,
                ray,
            });
        }
        self.cockpit_3d.session.is_holding_hand(MOUSE_RIGHT_HAND)
    }

    /// Releases the right mouse button if it holds a guard.
    pub(super) fn cockpit_3d_guard_released(&mut self) {
        if self.cockpit_3d.session.is_holding_hand(MOUSE_RIGHT_HAND) {
            self.dispatch_cockpit_3d(PointerEvent::Release {
                hand: MOUSE_RIGHT_HAND,
            });
        }
    }

    /// Handles mouse-wheel scroll over a 3D cockpit control; returns whether it hit one.
    pub(super) fn cockpit_3d_wheel(&mut self, rows: f64) -> bool {
        if !self.cockpit_3d_active() || !rows.is_finite() {
            return false;
        }
        let Some(ray) = self.cockpit_3d_ray(self.cursor_px) else {
            return false;
        };
        if self.cockpit_3d_control_m(ray).is_none() {
            return false;
        }
        self.cockpit_3d.wheel_accum += -rows;
        let steps = self.cockpit_3d.wheel_accum.trunc() as i32;
        if steps != 0 {
            self.cockpit_3d.wheel_accum -= f64::from(steps);
            self.dispatch_cockpit_3d(PointerEvent::Wheel { ray, steps });
        }
        true
    }

    /// Routes touch events to 3D cockpit controls when not taken by overlays or look drag.
    pub(super) fn cockpit_3d_touched(&mut self, id: u64, phase: TouchPhase, pos: [f64; 2]) -> bool {
        let hand = id ^ TOUCH_HAND_BIT;
        match phase {
            TouchPhase::Started => {
                if !self.cockpit_3d_active()
                    || !self.touch.is_idle()
                    || self.efb_workspace.ad_hoc.pick_mode.is_world_3d()
                    || self.cockpit_3d_over_efb(pos)
                {
                    return false;
                }
                let Some(ray) = self.cockpit_3d_ray(pos) else {
                    return false;
                };
                self.dispatch_cockpit_3d(PointerEvent::Press { hand, ray });
                if self.cockpit_3d.session.is_holding_hand(hand) {
                    self.cockpit_3d.touch_last.insert(id, pos);
                    true
                } else {
                    false
                }
            }
            TouchPhase::Moved => {
                let Some(prev_slot) = self.cockpit_3d.touch_last.get_mut(&id) else {
                    return false;
                };
                let prev = *prev_slot;
                *prev_slot = pos;
                let delta_px = self.cockpit_3d_delta_logical(prev, pos);
                self.dispatch_cockpit_3d(PointerEvent::Drag { hand, delta_px });
                true
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.cockpit_3d.touch_last.remove(&id).is_none() {
                    return false;
                }
                let event = if phase == TouchPhase::Cancelled {
                    PointerEvent::Cancel { hand }
                } else {
                    PointerEvent::Release { hand }
                };
                self.dispatch_cockpit_3d(event);
                true
            }
        }
    }

    /// Cancels every active 3D cockpit hold, releases spring-shut guards held open and takes
    /// the fingers off the screens.
    pub(super) fn cancel_cockpit_3d(&mut self) {
        self.let_go_of_screens();
        let actions = self
            .flight
            .cockpit_3d_state()
            .map(|(cockpit, _)| self.cockpit_3d.session.cancel(cockpit))
            .unwrap_or_default();
        self.submit_cockpit_3d_actions(actions);
        self.cockpit_3d.touch_last.clear();
        self.cockpit_3d.wheel_accum = 0.0;
        self.cockpit_3d.hover_sign = None;
        if matches!(self.hub.drag, Some(PointerDrag::Cockpit3d { .. })) {
            self.hub.drag = None;
        }
    }

    /// Evaluates 3D cockpit part poses once per frame and pushes updates to [`CockpitRig`].
    pub(super) fn step_cockpit_3d(&mut self) {
        let generation = self.flight.cockpit_3d_generation();
        let discontinuity = self.flight.discontinuity();
        if generation != self.cockpit_3d.generation {
            self.let_go_of_screens();
            self.cockpit_3d
                .reset_for_new_scene(generation, discontinuity);
        } else if discontinuity != self.cockpit_3d.discontinuity {
            self.cockpit_3d.discontinuity = discontinuity;
            self.cancel_cockpit_3d();
        }
        if !self.cockpit_in_reach() {
            self.let_go_of_screens();
        }
        let active = self.cockpit_3d_active();
        if !active {
            if self.cockpit_3d.session.is_holding() || self.cockpit_3d.session.has_held_guards() {
                self.cancel_cockpit_3d();
            }
            self.cockpit_3d.hover_sign = None;
        }
        let Some(scene) = self.flight.cockpit_3d_scene().cloned() else {
            self.cockpit_3d.pushed_transforms.clear();
            if let Some(rig) = self.cockpit_rig.as_mut() {
                rig.clear_cockpit_3d_poses();
            }
            return;
        };
        let now = self.flight.now();
        self.cockpit_3d.session.update(now);
        let still = self
            .flight
            .cockpit_3d_state()
            .map(|(cockpit, positions)| self.cockpit_3d.session.stay(now, cockpit, &positions));
        self.submit_cockpit_3d_actions(still.unwrap_or_default());
        let mut refresh_sign = false;
        if let Some((_, positions)) = self.flight.cockpit_3d_state() {
            let shown = self.cockpit_3d.session.shown(&positions, now);
            scene.evaluate(shown, &mut self.cockpit_3d.poses);
            if self.cockpit_3d.pushed_transforms.as_slice()
                != self.cockpit_3d.poses.prim_transforms()
            {
                self.cockpit_3d.pushed_transforms.clear();
                self.cockpit_3d
                    .pushed_transforms
                    .extend_from_slice(self.cockpit_3d.poses.prim_transforms());
                self.cockpit_3d.poses_revision = self.cockpit_3d.poses_revision.wrapping_add(1);
            }
            refresh_sign = active && self.cockpit_3d.session.active_control().is_some();
        }
        if refresh_sign {
            self.refresh_active_cockpit_3d_sign(&scene);
        }
        if let Some(rig) = self.cockpit_rig.as_mut() {
            rig.set_cockpit_3d_poses(
                scene.prim_paths(),
                self.cockpit_3d.poses.prim_transforms(),
                self.cockpit_3d.poses_revision,
            );
        }
    }

    /// Hover or active sign text shown over the cockpit view when pointing at a control.
    pub(super) fn cockpit_3d_hint(&self) -> Option<&str> {
        self.cockpit_3d_active()
            .then_some(self.cockpit_3d.hover_sign.as_deref())
            .flatten()
    }
}
