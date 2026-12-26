//! Where the controls of a cockpit stand, and what can change it.

/// A control by its panel and its place on it, both counted from zero in the cockpit's
/// inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ControlId {
    /// The panel.
    pub panel: u16,
    /// The control on the panel.
    pub control: u16,
}

/// Where one control stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// At the detent of this number, counted from zero along the control's travel. This
    /// is the one numbering of detents everywhere.
    Detent(u8),
    /// At this value of its range.
    At(f64),
    /// This many steps from where the flight began with it, clockwise for a positive
    /// number: a knob without ends. Steps one way and as many back are none.
    Turned(i32),
    /// Where it always is: nothing moves.
    Fixed,
}

impl Place {
    /// How far along its travel the place lies: the number of a detent, the value of a
    /// range, or the steps a knob was turned. `None` for a control that does not move.
    #[must_use]
    pub fn along(self) -> Option<f64> {
        match self {
            Self::Detent(place) => Some(f64::from(place)),
            Self::At(value) => Some(value),
            Self::Turned(steps) => Some(f64::from(steps)),
            Self::Fixed => None,
        }
    }
}

/// How one control stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    /// Where it stands.
    pub at: Place,
    /// Its guard is open. Always `false` for a control that has none.
    pub guard_open: bool,
}

/// Where every control of a cockpit stands. Plain data: a clone is its snapshot.
///
/// A cockpit makes it ([`Cockpit::at_rest`](crate::Cockpit::at_rest)) and changes it
/// ([`Cockpit::work`](crate::Cockpit::work), [`Cockpit::apply`](crate::Cockpit::apply)),
/// so that no control ever stands where it cannot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Positions {
    pub(super) panels: Vec<Vec<Standing>>,
}

impl Positions {
    /// These positions with those of `further` panels after them, as they stand in a cockpit
    /// that has the panels of both, in this order.
    #[must_use]
    pub fn followed_by(&self, further: &Self) -> Self {
        let panels = self.panels.iter().chain(&further.panels).cloned();
        Self {
            panels: panels.collect(),
        }
    }

    /// How the control at `id` stands.
    #[must_use]
    pub fn standing(&self, id: ControlId) -> Option<Standing> {
        self.panels
            .get(usize::from(id.panel))?
            .get(usize::from(id.control))
            .copied()
    }

    /// The number of the detent the control at `id` stands at; `None` for a control
    /// without detents.
    #[must_use]
    pub fn detent(&self, id: ControlId) -> Option<u8> {
        match self.standing(id)?.at {
            Place::Detent(place) => Some(place),
            Place::At(_) | Place::Turned(_) | Place::Fixed => None,
        }
    }

    /// The value the control at `id` stands at in its range; `None` for a control
    /// without a range.
    #[must_use]
    pub fn value(&self, id: ControlId) -> Option<f64> {
        match self.standing(id)?.at {
            Place::At(value) => Some(value),
            Place::Detent(_) | Place::Turned(_) | Place::Fixed => None,
        }
    }

    /// How many steps the control at `id` was turned since the flight began, clockwise
    /// for a positive number; `None` for a control that is no knob without ends.
    #[must_use]
    pub fn turned(&self, id: ControlId) -> Option<i32> {
        match self.standing(id)?.at {
            Place::Turned(steps) => Some(steps),
            Place::Detent(_) | Place::At(_) | Place::Fixed => None,
        }
    }

    pub(super) fn standing_mut(&mut self, id: ControlId) -> Option<&mut Standing> {
        self.panels
            .get_mut(usize::from(id.panel))?
            .get_mut(usize::from(id.control))
    }
}

/// What an aircraft's systems do in the cockpit without a hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CockpitEffect {
    /// A control moves: a breaker trips, a magnet lets a switch go. No guard keeps it.
    Move {
        /// The control.
        control: ControlId,
        /// Where it stands afterwards.
        to: Place,
    },
}

/// Why a control was not worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The cockpit has no control there.
    #[error("the cockpit has no such control")]
    NoSuchControl,
    /// The control has no place of that number, or the value is outside its range.
    #[error("the control has no such place")]
    NoSuchPlace,
    /// It is an opening or a blank plate.
    #[error("nothing moves there")]
    NothingMoves,
    /// A control without a range was asked to a value.
    #[error("the control has no range")]
    NotARange,
    /// A control that has ends was asked to turn by steps.
    #[error("the control has ends and is not turned by steps")]
    NotEndless,
    /// Its guard is shut and keeps it from this move.
    #[error("the guard of the control is shut")]
    GuardShut,
    /// It has no guard to open or shut.
    #[error("the control has no guard")]
    NoGuard,
    /// A wire that was broken cannot guard again.
    #[error("a broken wire is not shut again")]
    WireBroken,
    /// The value is not finite.
    #[error("the value is not finite")]
    NotFinite,
    /// The crew's action is none that works a control of a cockpit.
    #[error("the action works no control of a cockpit")]
    OtherAction,
}
