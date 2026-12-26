//! C-ABI entry points for coordinate formats, daylight, bearing references, crossing a point on a
//! bearing, time on target, leg sequencing, and what a saved plan keeps beside its route text.

use core::ffi::c_char;

use flightdeck_core::{FlightDeckSession, apply_waypoint_overrides, extract_waypoint_overrides};
use flightdeck_map::coords::format_coordinate_options;
use flightdeck_map::cross_bearing::{
    CrossBearingRequest, LEG_LENGTH_PRESETS_NM, MAX_LEG_LENGTH_NM, MIN_LEG_LENGTH_NM,
    cross_bearing_leg,
};
use flightdeck_map::flight_plan::{
    FlightPlanWaypoint, SequencingAction, SequencingInput, approx_magnetic_variation_deg,
    decide_sequencing, format_icao_coordinate, magnetic_to_true_deg, true_to_magnetic_deg,
};
use flightdeck_map::map_framing::{LegFraming, frame_leg};
use flightdeck_map::navdata::search::parse_typed_coordinate;
use flightdeck_map::tot::{TotInput, format_clock, parse_tot_entry, solve_tot};
use flightdeck_planning::daylight::Daylight;
use great_circle::LatLon;
use icao_fpl::WaypointNavOverride;
use serde_json::json;

use super::FlightDeckByteBuffer;
use super::fpl::{json_err, json_ok, read_json, read_str};

/// Writes one position in every format a pilot may need to read out or copy.
///
/// Returns a JSON array of `{ format, title, value, isDefault }`, empty when the position is not on
/// the globe. Off the Earth it has no MGRS entries.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_format_coordinate_options_json(
    lat_deg: f64,
    lon_deg: f64,
    is_earth: bool,
) -> FlightDeckByteBuffer {
    json_ok(&format_coordinate_options(lat_deg, lon_deg, is_earth))
}

/// Reads a position a pilot typed, as `{ latitudeDeg, longitudeDeg, ident, isRouteText }`, or JSON
/// `null` when the text is not a position. Off the Earth it reads no MGRS.
///
/// # Safety
///
/// `text_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_parse_coordinate_json(
    text_utf8: *const c_char,
    is_earth: bool,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    let text = unsafe { read_str(text_utf8) };
    json_ok(&text.and_then(|text| parse_typed_coordinate(text, is_earth)))
}

/// Identifier of the airport nearest a position, as a guess at where a flight has landed. Empty when
/// none is near.
///
/// # Safety
///
/// `session` must be null or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_nearest_airport_ident(
    session: *const FlightDeckSession,
    lat_deg: f64,
    lon_deg: f64,
    now_utc_s: f64,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    unsafe { session.as_ref() }
        .and_then(|session| session.nearest_airport_ident(lat_deg, lon_deg, now_utc_s))
        .map_or_else(FlightDeckByteBuffer::empty, |ident| {
            FlightDeckByteBuffer::from_vec(ident.into_bytes())
        })
}

/// Sunrise, sunset and civil twilight on the solar day that contains `at_unix`, as
/// `{ civilDawnUnix, sunriseUnix, sunsetUnix, civilDuskUnix, isNight }`. An event is `null` where
/// the sun does not reach its elevation that day.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_daylight_json(
    lat_deg: f64,
    lon_deg: f64,
    at_unix: i64,
) -> FlightDeckByteBuffer {
    json_ok(&Daylight::at(lat_deg, lon_deg, at_unix))
}

/// The map view `{ latitudeDeg, longitudeDeg, zoom }` that shows the leg of a `LegFraming` where an
/// overlay leaves the map free, or JSON `null` when it cannot be shown.
///
/// # Safety
///
/// `framing_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_frame_leg_json(
    framing_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    match unsafe { read_json::<LegFraming>(framing_json, "framing_json") } {
        Ok(framing) => json_ok(&frame_leg(&framing)),
        Err(reply) => reply,
    }
}

/// Writes a position as UTF-8 `DDMM[N|S]DDDMM[E|W]`, the way an ICAO route does.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_format_icao_coordinate(
    lat_deg: f64,
    lon_deg: f64,
) -> FlightDeckByteBuffer {
    FlightDeckByteBuffer::from_vec(format_icao_coordinate(lat_deg, lon_deg).into_bytes())
}

/// Converts a magnetic bearing at a place on the Earth to a true bearing in `0..360` degrees.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_magnetic_to_true_deg(
    magnetic_deg: f64,
    lat_deg: f64,
    lon_deg: f64,
) -> f64 {
    magnetic_to_true_deg(
        magnetic_deg,
        approx_magnetic_variation_deg(lat_deg, lon_deg),
    )
}

/// Converts a true bearing at a place on the Earth to a magnetic bearing in `0..360` degrees.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_true_to_magnetic_deg(
    true_deg: f64,
    lat_deg: f64,
    lon_deg: f64,
) -> f64 {
    true_to_magnetic_deg(true_deg, approx_magnetic_variation_deg(lat_deg, lon_deg))
}

/// Returns the leg lengths to offer for crossing a point on a bearing, and the range of a custom
/// one, as `{ presetsNm, minNm, maxNm }`.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_cross_bearing_leg_lengths_json() -> FlightDeckByteBuffer {
    json_ok(&json!({
        "presetsNm": LEG_LENGTH_PRESETS_NM,
        "minNm": MIN_LEG_LENGTH_NM,
        "maxNm": MAX_LEG_LENGTH_NM,
    }))
}

/// Computes the inbound leg of a `CrossBearingRequest` for a preview, as a `CrossBearingLeg`.
///
/// # Safety
///
/// `request_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_cross_bearing_leg_json(
    request_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    let request: CrossBearingRequest = match unsafe { read_json(request_json, "request_json") } {
        Ok(v) => v,
        Err(err) => return err,
    };
    match cross_bearing_leg(&request) {
        Ok(leg) => json_ok(&leg),
        Err(err) => json_err("InvalidCrossing", err),
    }
}

/// Solves a `TotInput` for the speed and time guidance to the next point with a time on target.
///
/// # Safety
///
/// `input_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_solve_tot_json(
    input_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    match unsafe { read_json::<TotInput>(input_json, "input_json") } {
        Ok(input) => json_ok(&solve_tot(&input)),
        Err(err) => err,
    }
}

/// Reads a time of day as the first such time at or after `not_before_utc_s`.
///
/// `utc_offset_s` is the offset of the clock the pilot reads; zero reads Zulu. Returns
/// `{ totUtcS }`, or an error whose message can be shown to the pilot.
///
/// # Safety
///
/// `entry_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_parse_tot_entry_json(
    entry_utf8: *const c_char,
    utc_offset_s: i32,
    not_before_utc_s: i64,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    let entry = unsafe { read_str(entry_utf8) }.unwrap_or_default();
    match parse_tot_entry(entry, utc_offset_s, not_before_utc_s) {
        Ok(tot_utc_s) => json_ok(&json!({ "totUtcS": tot_utc_s })),
        Err(err) => json_err("InvalidTime", err),
    }
}

/// Writes a time of day as UTF-8 `HH:MM:SS`, with `Z` when `utc_offset_s` is zero.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_format_clock(utc_s: i64, utc_offset_s: i32) -> FlightDeckByteBuffer {
    FlightDeckByteBuffer::from_vec(format_clock(utc_s, utc_offset_s).into_bytes())
}

/// Collects what the ICAO text of a route cannot carry, as JSON `WaypointNavOverride` entries.
///
/// # Safety
///
/// `waypoints_json` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_waypoint_overrides_extract_json(
    waypoints_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    match unsafe { read_json::<Vec<FlightPlanWaypoint>>(waypoints_json, "waypoints_json") } {
        Ok(waypoints) => json_ok(&extract_waypoint_overrides(&waypoints)),
        Err(err) => err,
    }
}

/// Puts saved overrides back onto a route compiled from its text, and returns the waypoints.
///
/// # Safety
///
/// Both arguments must be null or valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_waypoint_overrides_apply_json(
    overrides_json: *const c_char,
    waypoints_json: *const c_char,
) -> FlightDeckByteBuffer {
    // SAFETY: Same contract as this function.
    let overrides: Vec<WaypointNavOverride> =
        match unsafe { read_json(overrides_json, "overrides_json") } {
            Ok(v) => v,
            Err(err) => return err,
        };
    // SAFETY: Same contract as this function.
    match unsafe { read_json::<Vec<FlightPlanWaypoint>>(waypoints_json, "waypoints_json") } {
        Ok(waypoints) => json_ok(&apply_waypoint_overrides(&overrides, waypoints)),
        Err(err) => err,
    }
}

/// A position that may be absent.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlightDeckOptionalPoint {
    /// Whether the position is set.
    pub is_set: bool,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude in degrees.
    pub longitude_deg: f64,
}

impl FlightDeckOptionalPoint {
    fn get(self) -> Option<LatLon> {
        self.is_set
            .then_some(LatLon::new(self.latitude_deg, self.longitude_deg))
    }
}

/// Input of [`flightdeck_decide_sequencing`], which runs for every position fix.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FlightDeckSequencingInput {
    /// Present position.
    pub ownship: FlightDeckOptionalPoint,
    /// Where the active leg starts.
    pub leg_start: FlightDeckOptionalPoint,
    /// The point flown to.
    pub active: FlightDeckOptionalPoint,
    /// The point after it.
    pub next: FlightDeckOptionalPoint,
    /// Ground speed in knots.
    pub ground_speed_kt: f64,
    /// Radius of the body in metres.
    pub body_radius_meters: f64,
    /// Role of the active point in a procedure, as UTF-8, or null.
    pub role_tag_utf8: *const c_char,
    /// Whether the active point has to be flown over.
    pub is_fly_over: bool,
    /// Whether the active point has a time on target.
    pub has_time_on_target: bool,
    /// Whether the active point belongs to a missed approach.
    pub active_is_missed_approach: bool,
    /// Whether the next point belongs to a missed approach.
    pub next_is_missed_approach: bool,
    /// Whether sequencing is stopped.
    pub is_suspended: bool,
}

/// Output of [`flightdeck_decide_sequencing`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightDeckSequencingDecision {
    /// `0` keeps the active leg, `1` makes the next leg active, `2` stops sequencing.
    pub action: u8,
    /// Whether a point with a time on target has just been crossed.
    pub is_crossed: bool,
    /// Seconds since that crossing.
    pub crossed_ago_s: f64,
}

/// Decides whether the aircraft has passed the active point.
///
/// # Safety
///
/// `input.role_tag_utf8` must be null or a valid NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_decide_sequencing(
    input: FlightDeckSequencingInput,
) -> FlightDeckSequencingDecision {
    let mut result = FlightDeckSequencingDecision {
        action: 0,
        is_crossed: false,
        crossed_ago_s: 0.0,
    };
    let (Some(ownship), Some(active)) = (input.ownship.get(), input.active.get()) else {
        return result;
    };
    let decision = decide_sequencing(&SequencingInput {
        ownship,
        ground_speed_kt: input.ground_speed_kt,
        leg_start: input.leg_start.get(),
        active,
        next: input.next.get(),
        is_fly_over: input.is_fly_over,
        has_time_on_target: input.has_time_on_target,
        // SAFETY: Same contract as this function.
        role_tag: unsafe { read_str(input.role_tag_utf8) }.unwrap_or_default(),
        active_is_missed_approach: input.active_is_missed_approach,
        next_is_missed_approach: input.next_is_missed_approach,
        is_suspended: input.is_suspended,
        body_radius_meters: input.body_radius_meters,
    });
    result.action = match decision.action {
        SequencingAction::Hold => 0,
        SequencingAction::Advance => 1,
        SequencingAction::Suspend => 2,
    };
    if let Some(ago_s) = decision.crossed_ago_s {
        result.is_crossed = true;
        result.crossed_ago_s = ago_s;
    }
    result
}
