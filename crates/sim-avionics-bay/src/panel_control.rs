//! The keys and knobs that a set of avionics brings into the cockpit.

use crate::Signal;

/// A key or a knob on the face of one of the units of a set.
///
/// The set names it, the model of the aircraft says where it is, and the simulator works it
/// by mouse, finger, wheel and keyboard, as it does the aircraft's own controls. How it
/// stands comes to the set at every step as a signal of the control's own
/// ([`signal`](Self::signal)), whether the unit has power or not.
///
/// The two rings of a double knob and the push of a knob are controls of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelControl {
    /// The unit it is on, lower case, such as `flight_display`: the aircraft's name of the
    /// screen for a unit that has one, else of the place it is fitted in. Two units may
    /// each have a control of one name.
    pub unit: String,
    /// Its name on the unit, lower case, such as `menu`.
    pub name: String,
    /// What a person calls it.
    pub label: String,
    /// What a hand does with it.
    pub kind: PanelControlKind,
    /// What it is for on the keyboard, if a key works it.
    pub used_as: Option<PanelUse>,
}

/// What a hand does with a control of a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelControlKind {
    /// It is in while a hand holds it, and comes out when the hand goes. A press shorter
    /// than a step of the set is in for one step, and out for one before the next press.
    Key,
    /// It turns without an end, in clicks.
    Knob,
}

/// What the keyboard finds a control by, the same in every aircraft.
///
/// Where two controls are used as the same, the keyboard takes the first in the order of
/// [`AvionicsMaker::controls`](crate::AvionicsMaker::controls), but for a softkey that of the
/// unit the crew points at. What a set uses no control as still comes to it as a
/// [`PanelKey`](crate::PanelKey), and what it does use one as never does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PanelUse {
    /// The knob of the selected heading.
    Heading,
    /// The key that puts the selected heading on the present one.
    HeadingSync,
    /// The knob of the altimeter setting.
    Baro,
    /// The key that sets the altimeter to the setting at the nearest field.
    BaroLocal,
    /// The key that engages the autopilot and lets it go.
    Autopilot,
    /// The softkey of this number on its unit, counted from one at the left.
    Softkey(u8),
}

impl PanelControl {
    /// A key called `name` on `unit`, with `label` for a person.
    #[must_use]
    pub fn key(unit: &str, name: &str, label: &str) -> Self {
        Self::new((unit, name), label, PanelControlKind::Key)
    }

    /// A knob, or one ring of a knob, called `name` on `unit`, with `label` for a person.
    #[must_use]
    pub fn knob(unit: &str, name: &str, label: &str) -> Self {
        Self::new((unit, name), label, PanelControlKind::Knob)
    }

    fn new((unit, name): (&str, &str), label: &str, kind: PanelControlKind) -> Self {
        Self {
            unit: unit.to_owned(),
            name: name.to_owned(),
            label: label.to_owned(),
            kind,
            used_as: None,
        }
    }

    /// The same control, which the keyboard finds as `used_as`.
    #[must_use]
    pub const fn used_as(mut self, used_as: PanelUse) -> Self {
        self.used_as = Some(used_as);
        self
    }

    /// The name of the control in the whole cockpit: its unit and its name on it with a dot
    /// between. The model of the aircraft and [`signal`](Self::signal) call it so.
    #[must_use]
    pub fn id(&self) -> String {
        format!("{}.{}", self.unit, self.name)
    }

    /// The signal by which the set reads the control: for a key a state, `out` or `in`, for
    /// a knob its clicks since the set was switched on, clockwise positive
    /// ([`Signal::steps_turned`], which [`StepsTurned`](crate::StepsTurned) reads).
    #[must_use]
    pub fn signal(&self) -> Signal {
        match self.kind {
            PanelControlKind::Key => Signal::state(&self.id(), &["out", "in"]),
            PanelControlKind::Knob => Signal::steps_turned(&self.id()),
        }
    }
}

#[cfg(test)]
mod tests;
