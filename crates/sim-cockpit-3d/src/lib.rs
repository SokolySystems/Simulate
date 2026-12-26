//! Graphics-free 3D cockpit interaction: schema validation, live part poses, ray picking,
//! and pointer-to-[`sim_core::ControlWork`] gesture mapping.
//!
//! Any aircraft package that provides a [`sim_aircraft_systems::Cockpit`] inventory and a
//! `cockpit/controls.json` (schema v1) manifest can build a [`CockpitScene`]. Every state
//! change leaves as a [`sim_core::CrewAction::WorkControl`] for the cockpit's own rules.
//!
//! # Package data for hollow or multi-part controls
//!
//! Controls with open frames (such as control wheels, yokes, or open handles) must split
//! `touch` into multiple smaller oriented bounding boxes covering their solid limbs (hub,
//! horns, rim segments) instead of one enclosing box spanning the empty centre. That keeps
//! controls behind the opening reachable and stops buttons mounted on a horn from being
//! buried inside an oversized box. When a control has multiple independent motions (for
//! example, dual wheels or pedals), list `touch[].prims` matching each `motion[].prims`, and
//! declare `carried_by` on controls mounted on moving limbs.
//!
//! # Spring-shut guards with two hands or one mouse
//!
//! Send [`PointerEvent::GuardPress`] on one hand and hold it while another hand operates
//! the control with [`PointerEvent::Press`]. With a single mouse, click `GuardPress` once
//! to leave the guard open, then work the control normally; releasing the control (or
//! pressing the guard again, or calling [`PointerSession::cancel`]) shuts the guard.
//!
//! # Controls of avionics, and knobs that are pushed
//!
//! An aircraft can be flown with one set of avionics, another, or none. The manifest marks
//! the controls that come with avionics by `"avionics": true`; without them those entries
//! are left out ([`CockpitScene::left_out`]). Any other name the inventory lacks refuses the
//! manifest.
//!
//! A knob without ends that is pushed too is two controls, the knob and a button. The knob's
//! entry names the button with `"push": "<id>"`: a drag and the wheel turn the knob, a click
//! pushes the button, and a hand that stays still holds it in. That last needs
//! [`PointerSession::stay`] in every frame.

mod error;
mod geometry;
mod glass;
mod hands;
mod pick;
mod pose;
mod ray;
mod schema;
mod sign;

#[cfg(test)]
mod tests;

/// Package asset path for a 3D cockpit controls manifest (schema v1).
pub const CONTROLS_ASSET_PATH: &str = "cockpit/controls.json";

pub use error::Cockpit3dError;
pub use geometry::CockpitScene;
pub use glass::{Glass, GlassHit};
pub use hands::{PointerEvent, PointerSession};
pub use pick::{HitTarget, PickHit, Ray};
pub use pose::PoseBuffer;
pub use ray::{AirframeCamera, ray_from_screen};
pub use sign::control_sign;
