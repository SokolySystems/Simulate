//! What the radio units tell of themselves. A unit that says nothing is healthy.

use serde::{Deserialize, Serialize};

/// Why a communication radio needs the crew's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComFault {
    /// The pilot's push-to-talk key has been held too long, and is ignored.
    PilotKeyStuck,
    /// The copilot's push-to-talk key has been held too long, and is ignored.
    CopilotKeyStuck,
    /// Both push-to-talk keys have been held too long, and are ignored.
    BothKeysStuck,
    /// The transmitter does not work.
    Transmitter,
    /// The unit is too hot.
    Hot,
    /// The unit's supply is too low.
    LowSupply,
}

impl ComFault {
    /// What the crew reads.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::PilotKeyStuck => "PILOT PTT STUCK",
            Self::CopilotKeyStuck => "COPILOT PTT STUCK",
            Self::BothKeysStuck => "BOTH PTT STUCK",
            Self::Transmitter => "TX HARDWARE FAULT",
            Self::Hot => "TEMP TOO HIGH",
            Self::LowSupply => "SUPPLY VOLTAGE LOW",
        }
    }

    /// Whether nothing goes out from the radio.
    pub(crate) const fn silences(self) -> bool {
        matches!(self, Self::BothKeysStuck | Self::Transmitter)
    }
}

/// Why a navigation receiver needs the crew's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavFault {
    /// The receiver works, but needs service.
    NeedsService,
    /// The receiver has failed.
    Failed,
    /// The glideslope receiver works, but needs service.
    GlideslopeNeedsService,
    /// The glideslope receiver has failed.
    GlideslopeFailed,
    /// The remote transfer key is stuck.
    TransferKeyStuck,
}

impl NavFault {
    /// What the crew reads.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NeedsService => "VLOC NEEDS SERVICE",
            Self::Failed => "VLOC FAIL",
            Self::GlideslopeNeedsService => "GS NEEDS SERVICE",
            Self::GlideslopeFailed => "GS FAIL",
            Self::TransferKeyStuck => "RMT TRANSFER STUCK",
        }
    }
}

/// Why the transponder needs the crew's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransponderFault {
    /// The unit reports a fault.
    Failed,
    /// The unit is not configured for this aircraft.
    Misconfigured,
}

impl TransponderFault {
    /// What the crew reads.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Failed => "XPDR FAULT",
            Self::Misconfigured => "XPDR CONFIG ERROR",
        }
    }
}

/// What the radio units report beside what they receive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RadioUnits {
    /// What is wrong with each communication radio.
    pub com: [Option<ComFault>; 2],
    /// What is wrong with each navigation receiver.
    pub nav: [Option<NavFault>; 2],
    /// What is wrong with the transponder.
    pub transponder: Option<TransponderFault>,
    /// The transponder has just answered an interrogation.
    pub replying: bool,
    /// The marker beacon that only a receiver on high sensitivity picks up: 0 outer,
    /// 1 middle, 2 inner.
    pub faint_marker: Option<u8>,
}
