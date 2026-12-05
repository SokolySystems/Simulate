//! Typed errors returned by weather parsing, ingestion, and 4D sampling.

/// Error produced when parsing, validating, or sampling weather products.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WeatherError {
    /// A numerical parameter or atmospheric quantity is non-finite or outside physical bounds.
    #[error("invalid physical value for {field}: {detail}")]
    InvalidParameter {
        /// Name of the offending field.
        field: &'static str,
        /// Human-readable description.
        detail: String,
    },
    /// A raw METAR, winds-aloft, or NOTAM string could not be parsed.
    #[error("failed to parse {kind}: {detail}")]
    Parse {
        /// Product format (`METAR`, `FD`, `NOTAM`, etc.).
        kind: &'static str,
        /// Human-readable diagnostic.
        detail: String,
    },
    /// A JSON payload failed schema deserialization.
    #[error("weather JSON error: {0}")]
    Json(String),
    /// A gridded cube or radar mosaic has inconsistent dimensions or coordinates.
    #[error("malformed weather grid: {0}")]
    InvalidGrid(String),
    /// An underlying atmospheric model error occurred.
    #[error("atmosphere error: {0}")]
    Atmosphere(#[from] sim_atmosphere::AtmosphereError),
}
