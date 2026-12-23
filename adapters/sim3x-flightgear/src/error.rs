//! Why a line from FlightGear is not one of ours.

/// Why a line from FlightGear is not one of ours.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProtocolError {
    /// It is no text.
    #[error("the line is not text")]
    NotText(#[from] std::str::Utf8Error),
    /// Its end is missing.
    #[error("the line of {length} bytes is cut off")]
    CutOff {
        /// Its length.
        length: usize,
    },
    /// It does not begin as the lines of this protocol do.
    #[error("the line is of another protocol or another version of this one")]
    Foreign,
    /// It has more or fewer values than there are properties.
    #[error("the line has {found} values where {expected} belong")]
    Values {
        /// How many belong there.
        expected: usize,
        /// How many there are.
        found: usize,
    },
}
