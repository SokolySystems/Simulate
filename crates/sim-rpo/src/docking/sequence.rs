//! Phases of the docking sequence and actuator commands per phase.

use serde::Serialize;

use super::hexapod::{LegCommand, RETRACTED_EXTENSION_M};
use super::mechanism_spec::HexapodSpec;

/// Phase of the docking sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum DockingPhase {
    /// Ring held at ready-to-capture extension; nothing has touched.
    Ready,
    /// First contact sensed: actuators reach toward passive ring.
    Lunge,
    /// Magnets hold strikers; actuators hold position and slip.
    Attenuate,
    /// Actuators equalise to centre the ring on the tunnel.
    Align,
    /// Actuators shorten to bring hard-capture flanges together.
    Retract,
    /// Hooks close and build preload.
    HooksClosing,
    /// Hooks locked at preload.
    HardDocked,
    /// Capture was not achieved or was lost.
    Failed,
}

impl DockingPhase {
    /// Encoded phase code stored in the element's mode block.
    #[must_use]
    pub const fn code(self) -> f64 {
        match self {
            Self::Ready => 0.0,
            Self::Lunge => 1.0,
            Self::Attenuate => 2.0,
            Self::Align => 3.0,
            Self::Retract => 4.0,
            Self::HooksClosing => 5.0,
            Self::HardDocked => 6.0,
            Self::Failed => 7.0,
        }
    }

    /// Decodes a stored mode value into [`DockingPhase`].
    #[must_use]
    pub fn from_code(code: f64) -> Self {
        match code.round() as i64 {
            0 => Self::Ready,
            1 => Self::Lunge,
            2 => Self::Attenuate,
            3 => Self::Align,
            4 => Self::Retract,
            5 => Self::HooksClosing,
            6 => Self::HardDocked,
            _ => Self::Failed,
        }
    }

    /// Whether the capture magnets are energised.
    #[must_use]
    pub const fn magnets_on(self) -> bool {
        matches!(
            self,
            Self::Attenuate | Self::Align | Self::Retract | Self::HooksClosing | Self::HardDocked
        )
    }

    /// Whether the hooks are being driven or are locked.
    #[must_use]
    pub const fn hooks_on(self) -> bool {
        matches!(self, Self::HooksClosing | Self::HardDocked)
    }

    /// Whether loads in this phase pass through the soft-capture system alone.
    #[must_use]
    pub const fn is_soft_capture(self) -> bool {
        !matches!(self, Self::HooksClosing | Self::HardDocked)
    }

    /// Actuator command for this phase.
    #[must_use]
    pub fn leg_command(self, hexapod: &HexapodSpec) -> LegCommand {
        let ready = hexapod.length_at(hexapod.ready_extension_m);
        match self {
            Self::Ready => LegCommand {
                target_m: Some(ready),
                rate_m_s: hexapod.retract_rate_m_s,
                slip_n: hexapod.lunge_slip_n,
            },
            Self::Lunge => LegCommand {
                target_m: Some(hexapod.length_at(hexapod.max_extension_m)),
                rate_m_s: hexapod.lunge_rate_m_s,
                slip_n: hexapod.lunge_slip_n,
            },
            Self::Align => LegCommand {
                target_m: Some(ready),
                rate_m_s: hexapod.retract_rate_m_s,
                slip_n: hexapod.attenuate_slip_n,
            },
            Self::Retract => LegCommand {
                target_m: Some(hexapod.length_at(RETRACTED_EXTENSION_M)),
                rate_m_s: hexapod.retract_rate_m_s,
                slip_n: hexapod.attenuate_slip_n,
            },
            Self::HooksClosing | Self::HardDocked => LegCommand {
                target_m: None,
                rate_m_s: 0.0,
                slip_n: hexapod.lunge_slip_n,
            },
            Self::Attenuate | Self::Failed => LegCommand {
                target_m: None,
                rate_m_s: 0.0,
                slip_n: hexapod.attenuate_slip_n,
            },
        }
    }
}
