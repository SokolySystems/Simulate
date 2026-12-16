//! C-ABI entry points for 28-day ICAO AIRAC cycle codes and 56-day FAA chart editions.

use crate::bridge::FlightDeckByteBuffer;
use flightdeck_map::airac::{airac_code_at_unix, chart_56day_cycle_at_unix};

/// Returns the 4-digit ICAO AIRAC cycle code (`"2611"`) containing `unix_secs` UTC as UTF-8 bytes.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_airac_code_at_unix(unix_secs: i64) -> FlightDeckByteBuffer {
    FlightDeckByteBuffer::from_vec(airac_code_at_unix(unix_secs).into_bytes())
}

/// Returns the active 56-day FAA chart cycle window JSON containing `unix_secs` UTC.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_chart_56day_cycle_json(unix_secs: i64) -> FlightDeckByteBuffer {
    let cycle = chart_56day_cycle_at_unix(unix_secs);
    match serde_json::to_vec(&cycle) {
        Ok(bytes) => FlightDeckByteBuffer::from_vec(bytes),
        Err(_) => FlightDeckByteBuffer::empty(),
    }
}
