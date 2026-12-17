//! Standalone aircraft registration classifier, Mode S hex solver, ICAO Doc 8643 normalizer,
//! and civil aviation registry lookup response parsers.
//!
//! Designed with zero network or runtime dependencies so any client (EFB UI, FFI bridge, or backend
//! service) can inspect an arbitrary tail mark offline, resolve national authority routing, and
//! parse registry lookup responses into pre-fill suggestions for confirmation.

pub mod classify;
pub mod doc8643;
pub mod faa;
pub mod model;
pub mod nnumber_hex;

pub use classify::classify_registration;
pub use doc8643::{Doc8643Match, resolve_icao_type};
pub use faa::parse_faa_html;
pub use model::{
    AircraftRegistryRecord, RecordStatus, RegistrationClassification, RegistryAuthority,
    RegistryError,
};
pub use nnumber_hex::{format_mode_s_hex, nnumber_to_icao24};

/// Parses an HTTP registry lookup response body for `authority` and `normalized_tail`.
pub fn parse_lookup_response(
    authority: RegistryAuthority,
    normalized_tail: &str,
    body: &str,
) -> Result<AircraftRegistryRecord, RegistryError> {
    match authority {
        RegistryAuthority::UsFaa => faa::parse_faa_html(normalized_tail, body),
        other => Err(RegistryError::UnsupportedAuthority(
            other.display_label().to_string(),
        )),
    }
}
