//! What pressing something on the pages of the hazards does.

/// Works what this display shows of the hazards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum HazardAct {
    /// Shows the traffic nearer, or farther out when negative, by steps.
    ZoomTraffic(i32),
    /// Picks out the aircraft of this name, or none.
    Choose(Option<String>),
}

/// A window about the hazards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HazardWindow {
    /// Which of the terrain alerts are given.
    Sensitivity,
}
