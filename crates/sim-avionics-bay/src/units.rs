//! How many units of each sensor a set of avionics has.

/// The units of each kind that a set is made of. Each measures by itself, with errors of its
/// own, what the one aircraft gives them: its ports and its probes serve them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Units {
    /// Satellite receivers.
    pub receivers: u8,
    /// Attitude and heading references.
    pub attitudes: u8,
    /// Air data computers.
    pub air: u8,
    /// Standby instruments.
    pub standby: u8,
}

impl Default for Units {
    /// One of each.
    fn default() -> Self {
        Self {
            receivers: 1,
            attitudes: 1,
            air: 1,
            standby: 1,
        }
    }
}
