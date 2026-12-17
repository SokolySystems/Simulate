//! C-ABI entry points for [`icao_fpl`] domain validation, lifecycle state machine,
//! headless ViewModels, per-user [`JsonDirStore`], Phase 2 exchange/payloads, and Connext FPN dedup.

pub mod phase2;
pub mod protocol;
pub mod store;

use core::ffi::{CStr, c_char};

use icao_fpl::{
    AuthSessionGate, FaaFssPolicy, FiledPlanMeta, FilingAction, FilingPolicy, FlightPlanRecord,
    IcaoFlightPlan, PilotProfile, UserId, UserVehicle, parse_webhook_alert_json,
    viewmodel::{
        FlightPlanFormAction, FlightPlanFormState, FlightPlanListView, PilotProfileEditorAction,
        PilotProfileEditorState, VehicleEditorAction, VehicleEditorState,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::FlightDeckByteBuffer;

pub use phase2::{
    flightdeck_connext_decode_fpn_json, flightdeck_connext_encode_fpn_json,
    flightdeck_fpl_build_briefing_payload_json, flightdeck_fpl_exchange_export_fpl_xml,
    flightdeck_fpl_exchange_import_json, flightdeck_fpl_parse_comment_metadata_json,
};
pub use protocol::{
    flightdeck_fpl_apply_wire_response_json, flightdeck_fpl_prepare_wire_request_json,
};
pub use store::{
    flightdeck_fpl_store_delete_vehicle_json, flightdeck_fpl_store_list_plans_json,
    flightdeck_fpl_store_list_vehicles_json, flightdeck_fpl_store_load_pilot_json,
    flightdeck_fpl_store_remove_plan_json, flightdeck_fpl_store_save_pilot_json,
    flightdeck_fpl_store_set_default_vehicle_json, flightdeck_fpl_store_upsert_plan_json,
    flightdeck_fpl_store_upsert_vehicle_json,
};

pub(crate) unsafe fn read_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` is null or a valid NUL-terminated UTF-8 string.
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

pub(crate) fn json_ok<T: Serialize>(value: &T) -> FlightDeckByteBuffer {
    match serde_json::to_vec(value) {
        Ok(bytes) => FlightDeckByteBuffer::from_vec(bytes),
        Err(err) => json_err("SerializationError", err),
    }
}

pub(crate) fn json_err(code: &str, message: impl core::fmt::Display) -> FlightDeckByteBuffer {
    let payload = json!({ "error": { "code": code, "message": message.to_string() } });
    FlightDeckByteBuffer::from_vec(payload.to_string().into_bytes())
}

/// Validates an [`IcaoFlightPlan`] JSON payload and returns issues + canonical Field 10a/10b/18 strings.
///
/// # Safety
///
/// `plan_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_validate_plan_json(
    plan_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(plan_json) }) else {
        return json_err("InvalidArgument", "plan_json is null or invalid UTF-8");
    };
    let plan: IcaoFlightPlan = match serde_json::from_str(raw) {
        Ok(p) => p,
        Err(err) => return json_err("InvalidJson", err),
    };
    let issues = FaaFssPolicy::default().validate(&plan, now_unix);
    let f18 = plan.effective_field18(now_unix).format_canonical();
    json_ok(&json!({
        "issues": issues,
        "encoded10a": plan.encoded_field_10a(now_unix),
        "encoded10b": plan.encoded_field_10b(),
        "encodedField18": f18,
    }))
}

/// Creates a new `Draft` [`FlightPlanRecord`] pre-populated ONLY from `vehicle` and `pilot` (A-15).
///
/// # Safety
///
/// String pointers must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_draft_from_profile_json(
    plan_id: *const c_char,
    user_id: *const c_char,
    vehicle_json: *const c_char,
    pilot_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let (Some(pid_s), Some(uid_s), Some(v_s), Some(p_s)) = (
        unsafe { read_str(plan_id) },
        unsafe { read_str(user_id) },
        unsafe { read_str(vehicle_json) },
        unsafe { read_str(pilot_json) },
    ) else {
        return json_err("InvalidArgument", "null or non-UTF8 argument");
    };
    let Ok(pid) = icao_fpl::PlanId::new(pid_s) else {
        return json_err("InvalidArgument", "plan_id cannot be empty");
    };
    let Ok(uid) = UserId::new(uid_s) else {
        return json_err("InvalidArgument", "user_id cannot be empty");
    };
    let vehicle: UserVehicle = match serde_json::from_str(v_s) {
        Ok(v) => v,
        Err(err) => return json_err("InvalidJson", err),
    };
    let pilot: PilotProfile = match serde_json::from_str(p_s) {
        Ok(p) => p,
        Err(err) => return json_err("InvalidJson", err),
    };
    json_ok(&FlightPlanRecord::new_draft(
        pid, uid, &vehicle, &pilot, now_unix,
    ))
}

/// Applies a [`FilingAction`] JSON payload to a [`FlightPlanRecord`] JSON payload.
///
/// # Safety
///
/// Both pointers must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_apply_lifecycle_json(
    record_json: *const c_char,
    action_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let (Some(rec_s), Some(act_s)) = (unsafe { read_str(record_json) }, unsafe {
        read_str(action_json)
    }) else {
        return json_err("InvalidArgument", "null or non-UTF8 argument");
    };
    let record: FlightPlanRecord = match serde_json::from_str(rec_s) {
        Ok(r) => r,
        Err(err) => return json_err("InvalidJson", err),
    };
    let action: FilingAction = match serde_json::from_str(act_s) {
        Ok(a) => a,
        Err(err) => return json_err("InvalidJson", err),
    };
    match icao_fpl::apply_lifecycle_action(&record, action, &FaaFssPolicy::default(), now_unix) {
        Ok(updated) => json_ok(&updated),
        Err(err) => json_err("LifecycleError", err),
    }
}

/// Reconciles an external amendment onto a local [`FlightPlanRecord`] via 3-way merge (D-01..D-03).
///
/// # Safety
///
/// All pointers must be null or valid NUL-terminated UTF-8 C strings (`remote_meta_json` may be null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_reconcile_external_json(
    record_json: *const c_char,
    remote_plan_json: *const c_char,
    remote_meta_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let (Some(rec_s), Some(rp_s)) = (unsafe { read_str(record_json) }, unsafe {
        read_str(remote_plan_json)
    }) else {
        return json_err("InvalidArgument", "null or non-UTF8 argument");
    };
    let record: FlightPlanRecord = match serde_json::from_str(rec_s) {
        Ok(r) => r,
        Err(err) => return json_err("InvalidJson", err),
    };
    let remote_plan: IcaoFlightPlan = match serde_json::from_str(rp_s) {
        Ok(p) => p,
        Err(err) => return json_err("InvalidJson", err),
    };
    let remote_meta: Option<FiledPlanMeta> = match unsafe { read_str(remote_meta_json) } {
        Some(m) if !m.trim().is_empty() => match serde_json::from_str(m) {
            Ok(parsed) => Some(parsed),
            Err(err) => return json_err("InvalidJson", err),
        },
        _ => None,
    };
    json_ok(&record.reconcile_external_amendment(remote_plan, remote_meta, now_unix))
}

/// Decodes one webhook alert JSON payload across all 12 audited I-01 categories.
///
/// # Safety
///
/// `alert_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_parse_alert_json(
    alert_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(alert_json) }) else {
        return json_err("InvalidArgument", "alert_json is null or invalid UTF-8");
    };
    match parse_webhook_alert_json(raw, now_unix) {
        Ok(alert) => json_ok(&alert),
        Err(err) => json_err("InvalidAlert", err),
    }
}

/// Reduces a [`PilotProfileEditorState`] with an optional [`PilotProfileEditorAction`].
///
/// # Safety
///
/// `state_json` and `action_json` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_pilot_editor_reduce_json(
    state_json: *const c_char,
    action_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(state_s) = (unsafe { read_str(state_json) }) else {
        return json_err("InvalidArgument", "state_json is null or invalid UTF-8");
    };
    let state: PilotProfileEditorState = match serde_json::from_str(state_s) {
        Ok(s) => s,
        Err(err) => return json_err("InvalidJson", err),
    };
    match unsafe { read_str(action_json) } {
        Some(act_s) if !act_s.trim().is_empty() => {
            let act: PilotProfileEditorAction = match serde_json::from_str(act_s) {
                Ok(a) => a,
                Err(err) => return json_err("InvalidJson", err),
            };
            json_ok(&state.reduce(act))
        }
        _ => json_ok(&PilotProfileEditorState::new(state.profile)),
    }
}

/// Reduces a [`VehicleEditorState`] with an optional [`VehicleEditorAction`].
///
/// # Safety
///
/// `state_json` and `action_json` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_vehicle_editor_reduce_json(
    state_json: *const c_char,
    action_json: *const c_char,
) -> FlightDeckByteBuffer {
    let Some(state_s) = (unsafe { read_str(state_json) }) else {
        return json_err("InvalidArgument", "state_json is null or invalid UTF-8");
    };
    let state: VehicleEditorState = match serde_json::from_str(state_s) {
        Ok(s) => s,
        Err(err) => return json_err("InvalidJson", err),
    };
    match unsafe { read_str(action_json) } {
        Some(act_s) if !act_s.trim().is_empty() => {
            let act: VehicleEditorAction = match serde_json::from_str(act_s) {
                Ok(a) => a,
                Err(err) => return json_err("InvalidJson", err),
            };
            json_ok(&state.reduce(act))
        }
        _ => json_ok(&VehicleEditorState::new(state.vehicle)),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanFormInitPayload {
    record: FlightPlanRecord,
    auth_gate: AuthSessionGate,
}

/// Reduces a [`FlightPlanFormState`] (or initializes from `{record, authGate}` if `action_json` is null).
///
/// # Safety
///
/// `state_json` and `action_json` must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_plan_form_reduce_json(
    state_json: *const c_char,
    action_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let Some(state_s) = (unsafe { read_str(state_json) }) else {
        return json_err("InvalidArgument", "state_json is null or invalid UTF-8");
    };
    let state: FlightPlanFormState = match serde_json::from_str::<FlightPlanFormState>(state_s) {
        Ok(s) => s,
        Err(_) => match serde_json::from_str::<PlanFormInitPayload>(state_s) {
            Ok(init) => FlightPlanFormState::new(init.record, init.auth_gate, now_unix),
            Err(err) => return json_err("InvalidJson", err),
        },
    };
    match unsafe { read_str(action_json) } {
        Some(act_s) if !act_s.trim().is_empty() => {
            let act: FlightPlanFormAction = match serde_json::from_str(act_s) {
                Ok(a) => a,
                Err(err) => return json_err("InvalidJson", err),
            };
            json_ok(&state.reduce(act, now_unix))
        }
        _ => json_ok(&FlightPlanFormState::new(
            state.record,
            state.auth_gate,
            now_unix,
        )),
    }
}

/// Returns the authoritative ICAO/FAA documentation catalog for aircraft editor codes.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_fpl_vehicle_code_catalog_json() -> FlightDeckByteBuffer {
    json_ok(&icao_fpl::vehicle_code_catalog())
}

/// Projects user [`FlightPlanRecord`] JSON array into a sorted [`FlightPlanListView`] (F-01..F-04).
///
/// # Safety
///
/// `plans_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_fpl_plan_list_view_json(
    plans_json: *const c_char,
    now_unix: i64,
) -> FlightDeckByteBuffer {
    let Some(raw) = (unsafe { read_str(plans_json) }) else {
        return json_err("InvalidArgument", "plans_json is null or invalid UTF-8");
    };
    let plans: Vec<FlightPlanRecord> = match serde_json::from_str(raw) {
        Ok(list) => list,
        Err(err) => return json_err("InvalidJson", err),
    };
    json_ok(&FlightPlanListView::from_records(&plans, now_unix))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core::slice;
    use std::ffi::CString;

    fn take_json(buf: FlightDeckByteBuffer) -> serde_json::Value {
        let v = if buf.ptr.is_null() {
            serde_json::Value::Null
        } else {
            // SAFETY: Buffer created by `json_ok` / `json_err` in this module.
            serde_json::from_slice(unsafe { slice::from_raw_parts(buf.ptr, buf.len) }).unwrap()
        };
        // SAFETY: Freeing buffer once.
        unsafe { super::super::flightdeck_byte_buffer_free(buf) };
        v
    }

    #[test]
    fn parse_alert_and_list_view_roundtrip() {
        let alert =
            CString::new(r#"{"providerPlanId":"P1","alertType":"Convective SIGMET"}"#).unwrap();
        // SAFETY: Valid C string.
        let out =
            take_json(unsafe { flightdeck_fpl_parse_alert_json(alert.as_ptr(), 1_700_000_000) });
        assert_eq!(out["kind"], "ConvectiveSigmet");

        let empty = CString::new("[]").unwrap();
        // SAFETY: Valid C string.
        let list =
            take_json(unsafe { flightdeck_fpl_plan_list_view_json(empty.as_ptr(), 1_700_000_000) });
        assert_eq!(list["items"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn vehicle_code_catalog_exposes_all_code_groups() {
        let cat = take_json(flightdeck_fpl_vehicle_code_catalog_json());
        assert_eq!(cat["wakeTurbulence"].as_array().unwrap().len(), 3);
        assert_eq!(cat["comNav"].as_array().unwrap().len(), 37);
        assert_eq!(cat["transponder"].as_array().unwrap().len(), 9);
        assert_eq!(cat["adsb1090"].as_array().unwrap().len(), 2);
        assert_eq!(cat["adsbUat"].as_array().unwrap().len(), 2);
        assert_eq!(cat["surveillanceNil"]["code"], "N");
    }
}
