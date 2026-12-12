//! aerocred holder functions for the Flight Deck app (design-aerocred-client.md §5.2).
//!
//! Three synchronous calls; no state is kept on this side. The device key never
//! enters Rust: Swift signs `signingInput` with the Secure Enclave between
//! `prepare` and `finish`.
//!
//! Every function returns JSON in a [`FlightDeckByteBuffer`]: the result object
//! on success, `{"error":{"code","message"}}` on failure. Free it with
//! [`super::flightdeck_byte_buffer_free`].

use core::ffi::{CStr, c_char};
use core::slice;

use aerocred_holder::{
    Challenge, Error, PendingPresentation, StoredCredential, prepare_presentation,
};
use aerocred_sdjwt::Jwk;
use chrono::DateTime;
use serde_json::{Value, json};

use super::FlightDeckByteBuffer;

fn reply(value: Value) -> FlightDeckByteBuffer {
    FlightDeckByteBuffer::from_vec(value.to_string().into_bytes())
}

fn error(code: &str, message: impl core::fmt::Display) -> FlightDeckByteBuffer {
    reply(json!({ "error": { "code": code, "message": message.to_string() } }))
}

fn holder_error(err: &Error) -> FlightDeckByteBuffer {
    let code = match err {
        Error::MalformedCredential(_) => "MalformedCredential",
        Error::MalformedChallenge(_) => "MalformedChallenge",
        Error::AudienceMismatch { .. } => "AudienceMismatch",
        Error::EmptyAudience => "EmptyAudience",
        Error::SdJwt(_) => "SdJwt",
        _ => "Holder",
    };
    error(code, err)
}

/// Reads a NUL-terminated UTF-8 string, or `None` for null / invalid UTF-8.
///
/// # Safety
///
/// `ptr` must be null or point to a NUL-terminated string valid for the call.
unsafe fn read_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: caller guarantees a valid NUL-terminated string.
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

/// Reads a stored credential. Returns
/// `{issuer, vct, validFrom, expiresAt, holderThumbprint, boundToDevice}`; times
/// are unix seconds or null. `device_jwk_json` may be null, in which case
/// `boundToDevice` is null.
///
/// # Safety
///
/// Both pointers must be null or NUL-terminated strings valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aerocred_inspect_credential(
    credential: *const c_char,
    device_jwk_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: forwarded caller contract.
    let Some(credential) = (unsafe { read_str(credential) }) else {
        return error("InvalidArgument", "credential is null or not UTF-8");
    };
    let stored = match StoredCredential::parse(credential) {
        Ok(stored) => stored,
        Err(err) => return holder_error(&err),
    };
    // SAFETY: forwarded caller contract.
    let bound = match unsafe { read_str(device_jwk_json) } {
        None => Value::Null,
        Some(raw) => match serde_json::from_str::<Jwk>(raw) {
            Ok(jwk) => Value::Bool(stored.is_bound_to(&jwk)),
            Err(err) => {
                return error(
                    "InvalidArgument",
                    format!("device key is not an EC JWK: {err}"),
                );
            }
        },
    };
    reply(json!({
        "issuer": stored.issuer(),
        "vct": stored.vct(),
        "validFrom": stored.valid_from().map(|t| t.timestamp()),
        "expiresAt": stored.expires_at().map(|t| t.timestamp()),
        "holderThumbprint": stored.holder_jwk().thumbprint_sha256(),
        "boundToDevice": bound,
    }))
}

/// First half of a presentation. `expected_audience` is the app's own setting
/// (for leidos-relay, the server address it connects to); `challenge_json` is the
/// challenge response body, unparsed. Returns `{nonce, pending, signingInput}`.
/// If the challenge reports a different audience, returns an `AudienceMismatch`
/// error and nothing to sign.
///
/// # Safety
///
/// The string pointers must be null or NUL-terminated strings valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aerocred_prepare_presentation(
    credential: *const c_char,
    expected_audience: *const c_char,
    challenge_json: *const c_char,
    now_unix_secs: i64,
) -> FlightDeckByteBuffer {
    // SAFETY: forwarded caller contract.
    let args = unsafe {
        (
            read_str(credential),
            read_str(expected_audience),
            read_str(challenge_json),
        )
    };
    let (Some(credential), Some(audience), Some(challenge)) = args else {
        return error("InvalidArgument", "a string argument is null or not UTF-8");
    };
    let Some(now) = DateTime::from_timestamp(now_unix_secs, 0) else {
        return error("InvalidArgument", "now_unix_secs is out of range");
    };
    let result = StoredCredential::parse(credential)
        .and_then(|stored| Ok((stored, Challenge::parse(challenge)?)))
        .and_then(|(stored, challenge)| {
            let pending = prepare_presentation(&stored, audience, &challenge, now)?;
            Ok((challenge.nonce, pending))
        });
    match result {
        Ok((nonce, pending)) => match pending.signing_input() {
            Ok(input) => reply(json!({
                "nonce": nonce,
                "pending": pending.as_str(),
                "signingInput": input,
            })),
            Err(err) => error("SdJwt", err),
        },
        Err(err) => holder_error(&err),
    }
}

/// Second half: attaches the 64-byte JOSE `r||s` signature over `signingInput`.
/// Returns `{presentation}`.
///
/// # Safety
///
/// `pending` must be null or a NUL-terminated string; `signature` must be null or
/// point to `signature_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aerocred_finish_presentation(
    pending: *const c_char,
    signature: *const u8,
    signature_len: usize,
) -> FlightDeckByteBuffer {
    // SAFETY: forwarded caller contract.
    let Some(pending) = (unsafe { read_str(pending) }) else {
        return error("InvalidArgument", "pending is null or not UTF-8");
    };
    if signature.is_null() {
        return error("InvalidArgument", "signature is null");
    }
    // SAFETY: caller guarantees `signature_len` readable bytes.
    let signature = unsafe { slice::from_raw_parts(signature, signature_len) };
    match PendingPresentation::from_string(pending.to_owned()).finish(signature) {
        Ok(presentation) => reply(json!({ "presentation": presentation.as_str() })),
        Err(aerocred_sdjwt::Error::SignatureLength { expected, actual }) => error(
            "SignatureLength",
            format!("signature must be {expected} bytes (JOSE r||s), got {actual}"),
        ),
        Err(err) => error("SdJwt", err),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use aerocred_sdjwt::{IssuerParams, SigningKey, VerifyParams, issue, verify};
    use chrono::{Duration, Utc};
    use p256::ecdsa::signature::Signer as _;
    use serde_json::Map;
    use std::ffi::CString;

    const AUD: &str = "https://api-test.sokoly.systems";

    fn take(buf: FlightDeckByteBuffer) -> Value {
        let value = if buf.ptr.is_null() {
            Value::Null
        } else {
            // SAFETY: buffer produced by `from_vec` above, read before freeing.
            serde_json::from_slice(unsafe { slice::from_raw_parts(buf.ptr, buf.len) }).unwrap()
        };
        // SAFETY: freeing a buffer this module produced, exactly once.
        unsafe { super::super::flightdeck_byte_buffer_free(buf) };
        value
    }

    fn c(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    struct Fx {
        issuer: SigningKey,
        device: p256::ecdsa::SigningKey,
        device_jwk: String,
        credential: String,
    }

    fn fx() -> Fx {
        let issuer = SigningKey::generate();
        let device = p256::ecdsa::SigningKey::random(&mut rand_core::OsRng);
        let jwk = Jwk::from_verifying_key(device.verifying_key());
        let now = Utc::now();
        let issued = issue(
            &IssuerParams {
                issuer: "https://internal.flightdeck.sokoly.systems",
                subject: "s",
                vct: "https://flightdeck.sokoly.systems/vc/internal-tester",
                key_id: None,
                holder_key: &jwk,
                issued_at: now,
                valid_from: now - Duration::minutes(5),
                valid_until: Some(now + Duration::days(90)),
                visible_claims: Map::new(),
                selective_claims: Map::new(),
                status: None,
            },
            &issuer,
        )
        .unwrap();
        Fx {
            issuer,
            device,
            device_jwk: serde_json::to_string(&jwk).unwrap(),
            credential: issued.as_str().to_owned(),
        }
    }

    fn challenge(aud: &str) -> CString {
        c(&json!({"nonce": "n-1", "audience": aud, "purpose": "leidos-briefing", "expiresInSecs": 120}).to_string())
    }

    #[test]
    fn inspect_reports_binding() {
        let f = fx();
        // SAFETY: valid C strings for the call.
        let v = take(unsafe {
            flightdeck_aerocred_inspect_credential(
                c(&f.credential).as_ptr(),
                c(&f.device_jwk).as_ptr(),
            )
        });
        assert_eq!(v["boundToDevice"], true);
        assert_eq!(v["issuer"], "https://internal.flightdeck.sokoly.systems");
        assert!(v["expiresAt"].as_i64().unwrap() > Utc::now().timestamp());
        // SAFETY: null device key is allowed.
        let v = take(unsafe {
            flightdeck_aerocred_inspect_credential(c(&f.credential).as_ptr(), core::ptr::null())
        });
        assert_eq!(v["boundToDevice"], Value::Null);
        // SAFETY: null credential is reported, not dereferenced.
        let v = take(unsafe {
            flightdeck_aerocred_inspect_credential(core::ptr::null(), core::ptr::null())
        });
        assert_eq!(v["error"]["code"], "InvalidArgument");
        // SAFETY: valid C strings.
        let v = take(unsafe {
            flightdeck_aerocred_inspect_credential(
                c("not a credential").as_ptr(),
                core::ptr::null(),
            )
        });
        assert_eq!(v["error"]["code"], "MalformedCredential");
    }

    #[test]
    fn prepare_sign_finish_verifies() {
        let f = fx();
        let now = Utc::now();
        // SAFETY: valid C strings.
        let p = take(unsafe {
            flightdeck_aerocred_prepare_presentation(
                c(&f.credential).as_ptr(),
                c(AUD).as_ptr(),
                challenge(AUD).as_ptr(),
                now.timestamp(),
            )
        });
        assert_eq!(p["nonce"], "n-1");
        let sig: p256::ecdsa::Signature = f
            .device
            .sign(p["signingInput"].as_str().unwrap().as_bytes());
        let sig = sig.to_bytes();
        // SAFETY: valid C string and 64 readable bytes.
        let done = take(unsafe {
            flightdeck_aerocred_finish_presentation(
                c(p["pending"].as_str().unwrap()).as_ptr(),
                sig.as_ptr(),
                sig.len(),
            )
        });
        let presentation = aerocred_sdjwt::Presentation::from_string(
            done["presentation"].as_str().unwrap().to_owned(),
        );
        verify(
            &presentation,
            &VerifyParams {
                issuer_key: &f.issuer.verifying_key(),
                audience: AUD,
                nonce: "n-1",
                now,
            },
        )
        .unwrap();
    }

    #[test]
    fn audience_mismatch_and_bad_signatures_are_errors() {
        let f = fx();
        // SAFETY: valid C strings.
        let p = take(unsafe {
            flightdeck_aerocred_prepare_presentation(
                c(&f.credential).as_ptr(),
                c(AUD).as_ptr(),
                challenge("https://other.example").as_ptr(),
                Utc::now().timestamp(),
            )
        });
        assert_eq!(p["error"]["code"], "AudienceMismatch");
        assert!(p.get("signingInput").is_none());

        // SAFETY: valid C strings.
        let p = take(unsafe {
            flightdeck_aerocred_prepare_presentation(
                c(&f.credential).as_ptr(),
                c(AUD).as_ptr(),
                challenge(AUD).as_ptr(),
                Utc::now().timestamp(),
            )
        });
        let pending = c(p["pending"].as_str().unwrap());
        let der = [0u8; 71];
        // SAFETY: valid C string and 71 readable bytes.
        let e = take(unsafe {
            flightdeck_aerocred_finish_presentation(pending.as_ptr(), der.as_ptr(), der.len())
        });
        assert_eq!(e["error"]["code"], "SignatureLength");
        // SAFETY: null signature is reported, not dereferenced.
        let e = take(unsafe {
            flightdeck_aerocred_finish_presentation(pending.as_ptr(), core::ptr::null(), 64)
        });
        assert_eq!(e["error"]["code"], "InvalidArgument");
    }
}
