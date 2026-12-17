//! C-ABI entry points exposing [`aircraft_registry`] tail classification and registry parsing.

use core::ffi::{CStr, c_char};

use aircraft_registry::{RegistryAuthority, classify_registration, parse_lookup_response};
use serde_json::json;

use super::FlightDeckByteBuffer;

unsafe fn read_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` is null or a valid NUL-terminated UTF-8 C string.
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

fn json_err(code: &str, message: impl core::fmt::Display) -> FlightDeckByteBuffer {
    let payload = json!({ "error": { "code": code, "message": message.to_string() } });
    FlightDeckByteBuffer::from_vec(payload.to_string().into_bytes())
}

/// Classifies an aircraft tail registration mark offline (`N...`, `B-...`, `D-...`, etc.).
///
/// # Safety
///
/// `tail_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aircraft_classify_json(
    tail_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(tail) = (unsafe { read_str(tail_utf8) }) else {
        return json_err("InvalidArgument", "tail_utf8 is null or invalid UTF-8");
    };
    let result = classify_registration(tail);
    match serde_json::to_vec(&result) {
        Ok(bytes) => FlightDeckByteBuffer::from_vec(bytes),
        Err(err) => json_err("SerializationError", err),
    }
}

/// Parses an HTTP registry lookup response body for the specified authority JSON string.
///
/// # Safety
///
/// All string pointers must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aircraft_parse_lookup_json(
    authority_utf8: *const c_char,
    tail_utf8: *const c_char,
    body_utf8: *const c_char,
) -> FlightDeckByteBuffer {
    let (Some(auth_raw), Some(tail), Some(body)) = (
        unsafe { read_str(authority_utf8) },
        unsafe { read_str(tail_utf8) },
        unsafe { read_str(body_utf8) },
    ) else {
        return json_err("InvalidArgument", "null or invalid UTF-8 argument");
    };
    let quoted_auth = json!(auth_raw).to_string();
    let authority: RegistryAuthority = match serde_json::from_str(&quoted_auth) {
        Ok(a) => a,
        Err(err) => return json_err("InvalidAuthority", err),
    };
    match parse_lookup_response(authority, tail, body) {
        Ok(record) => match serde_json::to_vec(&record) {
            Ok(bytes) => FlightDeckByteBuffer::from_vec(bytes),
            Err(err) => json_err("SerializationError", err),
        },
        Err(err) => json_err("RegistryParseError", err),
    }
}
