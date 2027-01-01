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
//! # Controls on a column or a wheel that is no control itself
//!
//! The flight controls work a column and its wheel, which need not be controls of the
//! inventory. The manifest lists such a part in `carriers`, by a name and its `joints`, the
//! outermost first. A joint turns or slides as a motion does, and follows the flight control
//! that its `channel` names, `pitch` or `roll`: its `travel` is that at `least` (full forward
//! or left) and at `most` (full aft or right). A control on the part names it in `carried_by`.
//! [`CockpitScene::evaluate`] takes the flight controls the aircraft is drawn with, and
//! [`PoseBuffer::hide_flight_controls`] takes what is on them out of reach while they are not
//! drawn.
//!
//! A part that two controls press, as a rocker does at its two ends, is named by both, and one
//! of them is `carried_by` the other: the part then takes the motion of either.
//!
//! # Spring-shut guards with two hands or one mouse
//!
//! Send [`PointerEvent::GuardPress`] on one hand and hold it while another hand operates
//! the control with [`PointerEvent::Press`]. With a single mouse, click `GuardPress` once
//! to leave the guard open, then work the control normally; releasing the control (or
//! pressing the guard again, or calling [`PointerSession::cancel`]) shuts the guard.
//!
//! # Controls that not every aircraft has, and knobs that are pushed
//!
//! An aircraft can be flown with one set of avionics, another, or none. The manifest marks
//! the controls that come with avionics by `"avionics": true`; without them those entries
//! are left out ([`CockpitScene::left_out`]). So are those marked with `"panel": "<id>"` in an
//! aircraft without that panel, as one that a maker equips has its own in place of the
//! simulator's [`SwitchPanel`]. A separate `fittings` list can supply alternative parts for a
//! systems installation. Only entries with a matching control id on the stated panel enter
//! the scene. Required `controls` still reject unknown names. A detented motion may name the
//! mesh's zero-travel position with `drawn_at`, independent of where the switch rests.
//!
//! [`SwitchPanel`]: sim_aircraft_systems::conventional::SwitchPanel
//!
//! A knob without ends that is pushed too is two controls, the knob and a button. The knob's
//! entry names the button with `"push": "<id>"`: a drag and the wheel turn the knob, a click
//! pushes the button, and a hand that stays still holds it in. That last needs
//! [`PointerSession::stay`] in every frame. Its `touch` boxes stay where they are as it turns,
//! so for a wheel that stands half out of the panel they cover the half that does.
//!
//! A fitting with `fallback_for` names the avionics controls that take its place.
//! When any one is installed the fitting is omitted. A split rocker under one thumb
//! may have a `pair` with an adjacent spring `button` and directional `places`, one
//! per touch box. Both contacts must start at rest. One press closes both and the
//! same hand releases both, including on cancellation.
//!
//! A rocker box can specify `"rocker": true`. The third axis points out of its face.
//! A press on either end pushes that end in, even if the pin is inside the housing.
//! Wheel notches on a flap lever with both endpoints marked select successive catches.
//!
//! # Lamps
//!
//! The lamps that avionics light stand in `lamps`, each by its name and the `prims` that glow
//! with it. They are named apart from the controls: a lamp may be called as the key beside it,
//! and stands on a key only by the key's own `prims`, which then move it. The scene says where
//! they are ([`CockpitScene::lamp_prims`]) and not how they are lit.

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
pub use ray::{AirframeCamera, ray_from_screen, screen_from_point};
pub use sign::control_sign;
