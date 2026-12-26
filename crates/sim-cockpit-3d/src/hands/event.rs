//! What a hand or a pointer does.

#[cfg(doc)]
use super::PointerSession;
use crate::pick::Ray;

/// One pointer, guard, or wheel event delivered to a [`PointerSession`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    /// Primary pointer press along `ray` in airframe rest coordinates.
    Press {
        /// Logical hand or touch identifier (`0` for a single mouse).
        hand: u64,
        /// Pick ray.
        ray: Ray,
    },
    /// Guard press along `ray`, operating the hit control's guard even when the guard shares
    /// prims with the control or has no geometry of its own (such as a gate).
    ///
    /// With two hands, hold `GuardPress` with one hand while working the control with another
    /// `Press`. With one mouse, click `GuardPress` to leave a spring-shut guard open, then
    /// work the control normally; releasing the control (or pressing the guard again, or
    /// calling [`PointerSession::cancel`]) shuts the guard.
    GuardPress {
        /// Logical hand or touch identifier (`0` for a single mouse).
        hand: u64,
        /// Pick ray.
        ray: Ray,
    },
    /// Pointer movement while held, logical pixels (`+x` right, `+y` down).
    Drag {
        /// Logical hand or touch identifier.
        hand: u64,
        /// Incremental cursor motion.
        delta_px: [f64; 2],
    },
    /// Pointer release for one hand.
    Release {
        /// Logical hand or touch identifier.
        hand: u64,
    },
    /// Cancels one hand's active hold (e.g. lost touch capture).
    Cancel {
        /// Logical hand or touch identifier.
        hand: u64,
    },
    /// Scroll wheel over the control under `ray` (`> 0` forward/up, `< 0` back/down).
    Wheel {
        /// Pick ray.
        ray: Ray,
        /// Signed wheel detents.
        steps: i32,
    },
}
