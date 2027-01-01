//! Display state only. Currents, protection and power distribution belong to the plant.

/// Mechanical panel positions and individual lamp intensities sampled at one instant.
///
/// A panel slot is local to the aircraft. Only the installed contacts move. An unbound
/// contact stays at its authored rest position, which may be on or off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ElectricalPose {
    bound: u64,
    high: u64,
    /// Left and right wingtip flashes, including the pulse envelope, in [0, 1].
    pub strobe_norm: [f64; 2],
    /// Port, starboard and tail position lights in [0, 1].
    pub navigation_norm: [f64; 3],
    /// Taxi lamp, independent of the landing lamp, in [0, 1].
    pub taxi_norm: f64,
}

impl ElectricalPose {
    /// Set one detent, or release it to rest with `None`. Ignores slots beyond 63.
    pub fn set_contact(&mut self, slot: u8, position: Option<bool>) {
        let Some(bit) = 1_u64.checked_shl(u32::from(slot)) else {
            return;
        };
        self.bound &= !bit;
        self.high &= !bit;
        if let Some(high) = position {
            self.bound |= bit;
            if high {
                self.high |= bit;
            }
        }
    }

    /// Current detent of a switch or plunger, if the panel supplies one.
    #[must_use]
    pub fn contact(self, slot: u8) -> Option<bool> {
        let bit = 1_u64.checked_shl(u32::from(slot))?;
        (self.bound & bit != 0).then_some(self.high & bit != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_a_detent_keeps_its_neighbours() {
        let mut panel = ElectricalPose::default();
        for slot in [0, 62, 63, 64] {
            panel.set_contact(slot, Some(true));
        }
        panel.set_contact(62, Some(false));
        panel.set_contact(0, None);
        assert_eq!(panel.contact(0), None);
        assert_eq!(panel.contact(62), Some(false));
        assert_eq!(panel.contact(63), Some(true));
        assert_eq!(panel.contact(64), None);
    }
}
