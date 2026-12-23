//! Whether two builds mean the same by the same bytes.

use serde::{Deserialize, Serialize};

use crate::error::LinkError;

/// Identifies the types a link carries. The bytes on it do not describe themselves, so two
/// ends built from different types must not talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schema(u64);

impl Schema {
    /// The schema of links that carry states like `state`. Give both ends the same value to
    /// make it from, such as the avionics as they are when switched on: a field added,
    /// removed or moved changes its bytes.
    ///
    /// # Errors
    ///
    /// When the state cannot be written.
    pub fn of(state: &impl Serialize) -> Result<Self, LinkError> {
        let bytes = postcard::to_stdvec(state).map_err(LinkError::Write)?;
        // FNV-1a.
        let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Ok(Self(hash ^ bytes.len() as u64))
    }
}
