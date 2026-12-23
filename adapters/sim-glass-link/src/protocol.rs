//! What the two ends of a link must agree on.

use serde::{Deserialize, Serialize};

use crate::error::LinkError;

/// Names the panel a link shows and the form of its states and actions. The bytes on the
/// link do not describe themselves, so two ends that differ in either must not talk.
///
/// Whoever defines a panel gives it one of these, and a higher version with every change to
/// a type its states or actions are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol {
    panel: &'static str,
    version: u32,
}

impl Protocol {
    /// The protocol of the panel called `panel`, in the form called `version`.
    #[must_use]
    pub const fn new(panel: &'static str, version: u32) -> Self {
        Self { panel, version }
    }

    /// The name of the panel.
    #[must_use]
    pub const fn panel(&self) -> &'static str {
        self.panel
    }

    /// The form of its states and actions.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    pub(crate) fn spoken(&self) -> Spoken {
        Spoken {
            panel: self.panel.to_owned(),
            version: self.version,
        }
    }

    /// Checks that the other end `speaks` it.
    pub(crate) fn check(&self, speaks: &Spoken) -> Result<(), LinkError> {
        if speaks.panel != self.panel {
            return Err(LinkError::OtherPanel {
                panel: speaks.panel.clone(),
            });
        }
        if speaks.version != self.version {
            return Err(LinkError::OtherVersion {
                own: self.version,
                other: speaks.version,
            });
        }
        Ok(())
    }
}

/// A [`Protocol`] as the other end tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spoken {
    pub panel: String,
    pub version: u32,
}
