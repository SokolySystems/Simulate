//! What a crew does to a display unit: a finger on the glass, or a knob or key on the
//! bezel.

use serde::{Deserialize, Serialize};

use crate::Point;

/// A stage of one finger's contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchPhase {
    /// The finger came down.
    Down,
    /// It moved.
    Move,
    /// It lifted.
    Up,
    /// The system took the contact away; nothing it was doing happens.
    Cancel,
}

/// A knob on the bezel, named by its side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Knob {
    /// The left knob.
    Left,
    /// The right knob.
    Right,
}

/// A ring of a dual concentric knob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KnobRing {
    /// The large outer ring.
    Outer,
    /// The small inner ring.
    Inner,
}

/// One crew input to a display unit. `K` names the keys on the product's bezel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum UnitInput<K> {
    /// A finger on the glass.
    Touch {
        /// Which finger, for the length of its contact.
        finger: u32,
        /// The stage of its contact.
        phase: TouchPhase,
        /// Where, in the unit's own pixels.
        at: Point,
    },
    /// A knob ring turned by `detents`, clockwise positive.
    Turn {
        /// Which knob.
        knob: Knob,
        /// Which ring.
        ring: KnobRing,
        /// Detents, clockwise positive.
        detents: i32,
    },
    /// A knob pressed.
    Press(Knob),
    /// A key pressed and let go.
    Key(K),
    /// A key held.
    HoldKey(K),
}
