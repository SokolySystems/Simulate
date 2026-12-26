//! Decides when the aircraft has passed the active point and the next leg becomes active.

use great_circle::{LatLon, Sphere};

/// Slower than this the aircraft is on the ground and passes no points.
const MIN_GS_KT: f64 = 20.0;
const FLY_OVER_CAPTURE_NM: f64 = 0.25;
const MIN_TURN_LEAD_NM: f64 = 0.35;
const MAX_TURN_LEAD_NM: f64 = 2.5;
/// Ground speed divided by this is the lead for a turn, in nautical miles.
const TURN_LEAD_KT_PER_NM: f64 = 180.0;
/// A point with a time counts as crossed abeam up to at least this far to the side.
const MIN_ABEAM_CAPTURE_NM: f64 = 1.0;
/// A crossing is dated back by the time flown since abeam, at most by this much.
const MAX_DATING_BACK_S: f64 = 10.0;

/// Input of [`decide_sequencing`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequencingInput<'a> {
    /// Present position.
    pub ownship: LatLon,
    /// Ground speed in knots.
    pub ground_speed_kt: f64,
    /// Where the active leg starts, when it has a start.
    pub leg_start: Option<LatLon>,
    /// The point flown to.
    pub active: LatLon,
    /// The point after it.
    pub next: Option<LatLon>,
    /// Whether the active point has to be flown over.
    pub is_fly_over: bool,
    /// Whether the active point has a time on target.
    pub has_time_on_target: bool,
    /// Role of the active point in a procedure, such as `MAPt`.
    pub role_tag: &'a str,
    /// Whether the active point belongs to a missed approach.
    pub active_is_missed_approach: bool,
    /// Whether the next point belongs to a missed approach.
    pub next_is_missed_approach: bool,
    /// Whether the pilot or an earlier decision stopped sequencing.
    pub is_suspended: bool,
    /// Radius of the body in metres.
    pub body_radius_meters: f64,
}

/// What happens to the active leg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequencingAction {
    /// Keep the active leg.
    Hold,
    /// Make the next leg active.
    Advance,
    /// Stop sequencing: the pilot decides about the missed approach.
    Suspend,
}

/// Output of [`decide_sequencing`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequencingDecision {
    /// What happens to the active leg.
    pub action: SequencingAction,
    /// Seconds since the aircraft crossed the active point, when that point has a time on target
    /// and has been crossed.
    pub crossed_ago_s: Option<f64>,
}

/// Decides whether the aircraft has passed the active point.
///
/// A fly-by point passes early, when the turn to the next leg has to start. A point with a time on
/// target passes when the aircraft is abeam or beyond it, because the lead of a turn would put an
/// error of many seconds on the crossing time.
#[must_use]
pub fn decide_sequencing(input: &SequencingInput<'_>) -> SequencingDecision {
    let hold = SequencingDecision {
        action: SequencingAction::Hold,
        crossed_ago_s: None,
    };
    if input.ground_speed_kt.is_nan() || input.ground_speed_kt < MIN_GS_KT {
        return hold;
    }
    let crossed_ago_s = input
        .has_time_on_target
        .then(|| crossed_ago_s(input))
        .flatten();
    let has_passed = if input.has_time_on_target {
        crossed_ago_s.is_some()
    } else {
        has_passed(input)
    };
    let action = if !has_passed || input.is_suspended || input.next.is_none() {
        SequencingAction::Hold
    } else if is_missed_approach_point(input) {
        SequencingAction::Suspend
    } else {
        SequencingAction::Advance
    };
    SequencingDecision {
        action,
        crossed_ago_s,
    }
}

fn is_missed_approach_point(input: &SequencingInput<'_>) -> bool {
    input.role_tag.to_ascii_uppercase().contains("MAPT")
        || (!input.active_is_missed_approach && input.next_is_missed_approach)
}

fn has_passed(input: &SequencingInput<'_>) -> bool {
    let (distance_nm, bearing_from_active) = from_active(input, input.ownship);
    if input.is_fly_over {
        return distance_nm <= FLY_OVER_CAPTURE_NM;
    }
    if distance_nm <= MIN_TURN_LEAD_NM {
        return true;
    }
    let Some(next) = input.next else { return false };
    let outbound = from_active(input, next).1;
    // The turn starts once the aircraft is no longer well before the point.
    distance_nm <= turn_lead_nm(input)
        && (bearing_from_active - outbound).to_radians().cos() >= -0.10
}

fn crossed_ago_s(input: &SequencingInput<'_>) -> Option<f64> {
    let (distance_nm, bearing_from_active) = from_active(input, input.ownship);
    let Some(start) = input.leg_start else {
        return (distance_nm <= FLY_OVER_CAPTURE_NM).then_some(0.0);
    };
    let inbound_course = from_active(input, start).1 + 180.0;
    let beyond_nm = distance_nm * (bearing_from_active - inbound_course).to_radians().cos();
    let capture_nm = turn_lead_nm(input).max(MIN_ABEAM_CAPTURE_NM);
    (beyond_nm >= 0.0 && distance_nm <= capture_nm)
        .then(|| (beyond_nm * 3_600.0 / input.ground_speed_kt).min(MAX_DATING_BACK_S))
}

fn turn_lead_nm(input: &SequencingInput<'_>) -> f64 {
    (input.ground_speed_kt / TURN_LEAD_KT_PER_NM).clamp(MIN_TURN_LEAD_NM, MAX_TURN_LEAD_NM)
}

/// Distance in nautical miles and true bearing from the active point to `to`.
fn from_active(input: &SequencingInput<'_>, to: LatLon) -> (f64, f64) {
    let leg = Sphere::new(input.body_radius_meters).leg(input.active, to);
    (leg.distance_nm(), leg.initial_bearing_deg)
}

#[cfg(test)]
mod tests;
