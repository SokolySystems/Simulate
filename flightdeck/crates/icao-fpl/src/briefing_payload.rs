//! Flight Service route and area briefing request payload builders (audit A-14).

use serde_json::{Map, Value, json};

use crate::icao::{DurationHm, RouteField, normalize_alnum};
use crate::plan::{IcaoFlightPlan, time_util::unix_to_civil};
use crate::vehicle::UserVehicle;

/// Builds a Flight Service route briefing request JSON object directly from an [`IcaoFlightPlan`],
/// stripping any Item 15 `/<speed><level>` route modifiers per audit criterion A-14.
#[must_use]
pub fn build_route_briefing_payload(
    plan: &IcaoFlightPlan,
    corridor_width_nm: u16,
    not_a_briefing: bool,
    web_user_name: &str,
    include_ngb_type: bool,
    now_unix: i64,
) -> Value {
    let dep = plan.departure.as_ref().map_or("ZZZZ", |d| d.as_str());
    let dest = plan.destination.as_ref().map_or("ZZZZ", |d| d.as_str());
    let route_str = RouteField::parse(&plan.route_raw)
        .map(|r| r.for_navlog_or_briefing())
        .unwrap_or_else(|_| "DCT".to_owned());
    let dep_utc = plan
        .departure_schedule
        .departure_utc_unix
        .unwrap_or(now_unix);
    let dep_iso = unix_to_civil(dep_utc, 0).format_iso_utc();
    let duration_iso = plan
        .total_eet
        .unwrap_or_else(|| DurationHm::from_hm(1, 0))
        .to_iso8601();
    let mut body = Map::new();
    body.insert("type".to_owned(), Value::String("ICAO".to_owned()));
    body.insert(
        "flightRules".to_owned(),
        Value::String(plan.flight_rules.as_str().to_owned()),
    );
    body.insert(
        "aircraftType".to_owned(),
        Value::String(plan.aircraft_type.item9_code()),
    );
    body.insert("departure".to_owned(), Value::String(dep.to_owned()));
    body.insert("destination".to_owned(), Value::String(dest.to_owned()));
    body.insert("departureInstant".to_owned(), Value::String(dep_iso));
    body.insert("flightDuration".to_owned(), Value::String(duration_iso));
    body.insert("route".to_owned(), Value::String(route_str));
    body.insert(
        "altitude".to_owned(),
        json!({"kind": "feet", "value": plan.cruising_level.approx_feet()}),
    );
    body.insert(
        "speed".to_owned(),
        json!({"kind": "knots", "value": plan.cruising_speed.approx_knots()}),
    );
    body.insert(
        "routeCorridorWidth".to_owned(),
        Value::Number(corridor_width_nm.clamp(25, 100).into()),
    );
    body.insert("notABriefing".to_owned(), Value::Bool(not_a_briefing));
    body.insert("includeCodedMessages".to_owned(), Value::Bool(true));
    if !not_a_briefing {
        body.insert(
            "aircraftIdentifier".to_owned(),
            Value::String(plan.aircraft_id.item7_code()),
        );
        let user = web_user_name.trim();
        if !user.is_empty() {
            body.insert("webUserName".to_owned(), Value::String(user.to_owned()));
        }
    }
    if include_ngb_type {
        body.insert("briefingType".to_owned(), Value::String("NGB".to_owned()));
    }
    Value::Object(body)
}

/// Builds a Flight Service area briefing request JSON object from a [`UserVehicle`].
#[must_use]
pub fn build_area_briefing_payload(
    fix_name: &str,
    radius_nm: u16,
    vehicle: &UserVehicle,
    not_a_briefing: bool,
    web_user_name: &str,
    include_ngb_type: bool,
    departure_utc_unix: i64,
) -> Value {
    let dep_iso = unix_to_civil(departure_utc_unix, 0).format_iso_utc();
    let mut body = Map::new();
    body.insert(
        "fixName".to_owned(),
        Value::String(fix_name.trim().to_ascii_uppercase()),
    );
    body.insert("departureInstant".to_owned(), Value::String(dep_iso));
    body.insert(
        "briefingRadius".to_owned(),
        Value::Number(radius_nm.clamp(2, 100).into()),
    );
    body.insert("notABriefing".to_owned(), Value::Bool(not_a_briefing));
    body.insert("includeCodedMessages".to_owned(), Value::Bool(true));
    if !not_a_briefing {
        body.insert(
            "aircraftIdentifier".to_owned(),
            Value::String(normalize_alnum(&vehicle.identity.registration, 7)),
        );
        let user = web_user_name.trim();
        if !user.is_empty() {
            body.insert("webUserName".to_owned(), Value::String(user.to_owned()));
        }
    }
    if include_ngb_type {
        body.insert("briefingType".to_owned(), Value::String("NGB".to_owned()));
    }
    Value::Object(body)
}
