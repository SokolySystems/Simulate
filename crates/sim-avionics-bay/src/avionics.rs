//! A set of avionics that has power.

use std::any::Any;

use sim_core::TickSpan;

use crate::{Asks, Fault, PanelKey, Readings, RoutePoint, ServoDemand, Units, Wanted};

/// Avionics switched on in the aircraft flown.
///
/// A step depends on the set and its readings alone, so a flight repeats with them, bit for
/// bit. The panel of the same maker knows the type behind the trait and takes it from
/// [`Any`].
pub trait InstalledAvionics: Any {
    /// The time between two steps. It does not change.
    fn period(&self) -> TickSpan;

    /// How many units of each sensor the set has. It does not change while it has power.
    fn units(&self) -> Units {
        Units::default()
    }

    /// Goes on by one [`period`](Self::period) with what the sensors give at its end, and
    /// says what the servos are to do until the next step. In an aircraft with systems the
    /// demand goes to them: they own the clutches and the power, and give the
    /// [`ServoReport`](crate::ServoReport).
    fn step(&mut self, readings: &Readings<'_>) -> ServoDemand;

    /// The same set, to come back to when the flight is taken back to this moment. It has to
    /// go on from there exactly as this one does.
    fn copy(&self) -> Box<dyn InstalledAvionics>;

    /// The power goes. The maker keeps what the set is to remember. A copy that a flight was
    /// not taken back to is dropped without this, and so is the set itself when a copy of it
    /// goes on in its place. A flight can come back to a copy of a set whose power has gone;
    /// that one is switched off in its turn.
    fn switch_off(&mut self) {}

    /// The points of the route in use, the first flown first, and no points while none is
    /// entered. The rest of the simulator follows every change of it. `None` in a set that
    /// has no routes at all, which does not change while it has power.
    fn route(&self) -> Option<Vec<RoutePoint>> {
        None
    }

    /// The route through `points` is offered from outside, in place of one offered before.
    /// The set may take it into use at once, or ask its crew first; until then
    /// [`route`](Self::route) stays as it is. Without points nothing is offered any more. A
    /// set without routes is offered none.
    fn offer_route(&mut self, _points: &[RoutePoint]) {}

    /// The point of the route in use the set flies to, counted from zero.
    fn active_point(&self) -> Option<usize> {
        None
    }

    /// Another autopilot was flying and has let go: the set's own is to fly on, along the
    /// route in use if there is one. Returns whether the set's autopilot is engaged now; that
    /// it was asked or its key pressed is not enough. After `false` nobody but the pilot
    /// flies, and the pilot is told so.
    #[must_use]
    fn take_autopilot(&mut self) -> bool;

    /// Does what a key of the keyboard stands for on the set.
    fn press(&mut self, key: PanelKey);

    /// What the set asks of its aircraft by name, as its last step left it; `None` in a set
    /// that asks nothing. It is read after every step, and stands until the next. The
    /// aircraft decides what comes of it, and the hand of the crew on a control goes first.
    ///
    /// A value has to be finite, and for a state a place in its list. The simulator
    /// refuses the aircraft's step on one that is not.
    fn asks(&self) -> Option<&Asks> {
        None
    }

    /// The signals the set reads of those its aircraft tells by name
    /// ([`Readings::signals`]), as it found them when it was switched on; `None` in a set
    /// that reads none. Nothing in a flight depends on the answer: it is there to ask which
    /// of them the aircraft does not tell and why ([`Wanted::untold`]). A set that reads
    /// signals and does not answer hides its misspelt names.
    fn wanted(&self) -> Option<&Wanted> {
        None
    }

    /// What an instructor can break, with what is broken now.
    fn faults(&self) -> Vec<Fault> {
        Vec::new()
    }

    /// Breaks or mends the fault called `id`; `false` when the set has none of that name.
    fn switch_fault(&mut self, _id: &str, _active: bool) -> bool {
        false
    }
}
