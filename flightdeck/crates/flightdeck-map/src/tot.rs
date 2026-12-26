//! Time on target: flies to cross a point at a time the pilot sets.
//!
//! The solver keeps no memory. The caller passes the last crossing with its time, so a result
//! depends only on its input and every client shows the same guidance.

mod clock;
mod wording;

use great_circle::{LatLon, Sphere};
use serde::{Deserialize, Serialize};

pub use clock::{TotEntryError, format_clock, parse_tot_entry};
pub use wording::TotWords;

/// Predicted lateness or earliness that still counts as on time, in seconds.
pub const ON_TIME_TOLERANCE_S: f64 = 10.0;
/// How long the result of a crossing stays up, in seconds.
pub const CROSSED_HOLD_S: f64 = 5.0;
/// Below this ground speed a prediction means nothing: the aircraft is taxiing or parked.
pub const MIN_PREDICTION_GS_KT: f64 = 20.0;
/// Ground speeds above this are not asked for.
pub const MAX_REQUIRED_GS_KT: f64 = 999.0;
/// A missed time stops asking for attention after this long, in seconds.
const MISSED_ATTENTION_S: f64 = 1_800.0;

/// One route point as the solver needs it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotRoutePoint {
    /// Waypoint UUID.
    pub id: String,
    /// Waypoint identifier.
    pub ident: String,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude in degrees.
    pub longitude_deg: f64,
    /// Time to cross the point, in seconds since the Unix epoch.
    #[serde(default)]
    pub tot_utc_s: Option<i64>,
}

/// Present position and speed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotOwnship {
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude in degrees.
    pub longitude_deg: f64,
    /// Ground speed in knots.
    #[serde(default)]
    pub ground_speed_kt: Option<f64>,
}

/// A point with a time on target that the aircraft has crossed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotCrossing {
    /// UUID of the waypoint crossed.
    pub waypoint_id: String,
    /// Identifier of the waypoint crossed.
    pub ident: String,
    /// Time it was to be crossed.
    pub tot_utc_s: i64,
    /// Time it was crossed.
    pub crossed_utc_s: f64,
}

/// Input of [`solve_tot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotInput {
    /// The route in order.
    pub route: Vec<TotRoutePoint>,
    /// Index of the point flown to.
    pub active_index: usize,
    /// Present position, when there is one.
    #[serde(default)]
    pub ownship: Option<TotOwnship>,
    /// Current time in seconds since the Unix epoch.
    pub now_utc_s: f64,
    /// The last crossing of a point with a time on target.
    #[serde(default)]
    pub crossing: Option<TotCrossing>,
    /// Radius of the body in metres.
    pub body_radius_meters: f64,
    /// Offset of the clock the pilot reads from UTC, in seconds; zero shows Zulu.
    #[serde(default)]
    pub display_utc_offset_s: i32,
}

/// What the pilot has to do about the time on target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TotPhase {
    /// No usable position or speed: the plan is shown, not a prediction.
    Planning,
    /// Predicted late by more than the tolerance.
    SpeedUp,
    /// Predicted early by the tolerance or more.
    SlowDown,
    /// Predicted within the tolerance.
    OnSpeed,
    /// The point was just crossed.
    FixCrossed,
    /// The time passed before the point was crossed.
    Missed,
}

/// Guidance to the next time on target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotGuidance {
    /// What to do.
    pub phase: TotPhase,
    /// UUID of the target.
    pub waypoint_id: String,
    /// Identifier of the target.
    pub ident: String,
    /// Time to cross it, in seconds since the Unix epoch.
    pub tot_utc_s: i64,
    /// Distance to it along the route, in nautical miles.
    pub remaining_nm: Option<f64>,
    /// Time left until the time on target; negative once it has passed.
    pub remaining_s: f64,
    /// Present ground speed in knots.
    pub ground_speed_kt: Option<f64>,
    /// Ground speed that crosses the target on time, at most [`MAX_REQUIRED_GS_KT`].
    pub required_gs_kt: Option<f64>,
    /// Change of ground speed that crosses the target on time.
    pub delta_gs_kt: Option<f64>,
    /// Predicted time over the target; the actual time once crossed.
    pub eta_utc_s: Option<f64>,
    /// Predicted time minus time on target, positive when late; the actual error once crossed.
    pub eta_error_s: Option<f64>,
    /// Whether no ground speed up to [`MAX_REQUIRED_GS_KT`] is enough.
    pub is_unable: bool,
    /// Whether the guidance should come up by itself.
    pub wants_attention: bool,
    /// The same in the words a cockpit strip shows.
    pub words: TotWords,
}

/// The state of one time on target in the route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotPoint {
    /// UUID of the waypoint.
    pub waypoint_id: String,
    /// Time on target on the pilot's clock.
    pub clock: String,
    /// Predicted time minus time on target, positive when late; absent without a prediction.
    pub eta_error_s: Option<f64>,
    /// Predicted lateness or earliness in words; absent without a prediction.
    pub deviation: Option<String>,
}

/// Output of [`solve_tot`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotSolution {
    /// Guidance to the next target, when the route has one.
    pub guidance: Option<TotGuidance>,
    /// Every time on target in the route.
    pub points: Vec<TotPoint>,
}

/// Solves the guidance to the nearest time on target ahead.
///
/// One state wins in this order: a crossing within [`CROSSED_HOLD_S`], a time that has passed, no
/// usable position or speed, and then the prediction.
#[must_use]
pub fn solve_tot(input: &TotInput) -> TotSolution {
    let first_ahead = first_index_ahead(input);
    let points = input
        .route
        .iter()
        .enumerate()
        .filter_map(|(idx, point)| {
            let tot = point.tot_utc_s?;
            let error = (idx >= first_ahead)
                .then(|| predicted_error_s(input, idx, tot))
                .flatten();
            Some(TotPoint {
                waypoint_id: point.id.clone(),
                clock: format_clock(tot, input.display_utc_offset_s),
                eta_error_s: error,
                deviation: error.map(wording::deviation),
            })
        })
        .collect();
    TotSolution {
        guidance: crossed_guidance(input).or_else(|| target_guidance(input, first_ahead)),
        points,
    }
}

/// Skips the point just crossed even while it is still the active one, as the last point of a
/// route stays. A new time on that point makes it a target again.
fn first_index_ahead(input: &TotInput) -> usize {
    let Some(crossing) = &input.crossing else {
        return input.active_index;
    };
    let crossed = input
        .route
        .iter()
        .skip(input.active_index)
        .position(|point| {
            let is_same_point = point.id == crossing.waypoint_id || point.ident == crossing.ident;
            is_same_point && point.tot_utc_s == Some(crossing.tot_utc_s)
        });
    crossed.map_or(input.active_index, |offset| {
        input.active_index.saturating_add(offset).saturating_add(1)
    })
}

fn crossed_guidance(input: &TotInput) -> Option<TotGuidance> {
    let crossing = input.crossing.as_ref()?;
    if !(0.0..CROSSED_HOLD_S).contains(&(input.now_utc_s - crossing.crossed_utc_s)) {
        return None;
    }
    let mut guidance = TotGuidance {
        phase: TotPhase::FixCrossed,
        waypoint_id: crossing.waypoint_id.clone(),
        ident: crossing.ident.clone(),
        tot_utc_s: crossing.tot_utc_s,
        remaining_nm: None,
        remaining_s: crossing.tot_utc_s as f64 - input.now_utc_s,
        ground_speed_kt: ground_speed_kt(input),
        required_gs_kt: None,
        delta_gs_kt: None,
        eta_utc_s: Some(crossing.crossed_utc_s),
        eta_error_s: Some(crossing.crossed_utc_s - crossing.tot_utc_s as f64),
        is_unable: false,
        wants_attention: true,
        words: TotWords::default(),
    };
    guidance.words = wording::words(&guidance, input.display_utc_offset_s);
    Some(guidance)
}

fn target_guidance(input: &TotInput, first_ahead: usize) -> Option<TotGuidance> {
    if !input.now_utc_s.is_finite() {
        return None;
    }
    let (idx, target, tot) = input
        .route
        .iter()
        .enumerate()
        .skip(first_ahead)
        .find_map(|(idx, point)| Some((idx, point, point.tot_utc_s?)))?;
    let remaining_s = tot as f64 - input.now_utc_s;
    let remaining_nm = remaining_distance_nm(input, idx);
    let ground_speed_kt = ground_speed_kt(input);
    let error = predicted_error_s(input, idx, tot);
    let phase = match error {
        _ if remaining_s < 0.0 => TotPhase::Missed,
        None => TotPhase::Planning,
        Some(late_s) => predicted_phase(late_s),
    };
    let needed = (phase != TotPhase::Missed)
        .then_some(remaining_nm)
        .flatten()
        .map(|nm| required_gs_kt(nm, remaining_s));
    let required = needed.map(|kt| kt.min(MAX_REQUIRED_GS_KT));
    let is_unable = needed.is_some_and(|kt| kt > MAX_REQUIRED_GS_KT);
    // Against a capped speed the difference would read as one the pilot could fly.
    let has_delta = error.is_some() && phase != TotPhase::Missed && !is_unable;
    let mut guidance = TotGuidance {
        phase,
        waypoint_id: target.id.clone(),
        ident: target.ident.clone(),
        tot_utc_s: tot,
        remaining_nm,
        remaining_s,
        ground_speed_kt,
        required_gs_kt: required,
        delta_gs_kt: required
            .zip(ground_speed_kt)
            .filter(|_| has_delta)
            .map(|(required, gs)| required - gs),
        eta_utc_s: error.map(|late| tot as f64 + late),
        eta_error_s: error,
        is_unable,
        wants_attention: remaining_s >= -MISSED_ATTENTION_S,
        words: TotWords::default(),
    };
    guidance.words = wording::words(&guidance, input.display_utc_offset_s);
    Some(guidance)
}

/// Ten seconds late is still on time; ten seconds early is not.
fn predicted_phase(late_s: f64) -> TotPhase {
    if late_s > ON_TIME_TOLERANCE_S {
        TotPhase::SpeedUp
    } else if late_s <= -ON_TIME_TOLERANCE_S {
        TotPhase::SlowDown
    } else {
        TotPhase::OnSpeed
    }
}

/// Infinite when no time is left to cover a distance, and zero when there is none to cover.
fn required_gs_kt(remaining_nm: f64, remaining_s: f64) -> f64 {
    if remaining_nm <= 0.0 {
        0.0
    } else if remaining_s <= 0.0 {
        f64::INFINITY
    } else {
        remaining_nm * 3_600.0 / remaining_s
    }
}

fn valid_ownship(input: &TotInput) -> Option<TotOwnship> {
    input
        .ownship
        .filter(|own| (-90.0..=90.0).contains(&own.latitude_deg) && own.longitude_deg.is_finite())
}

fn ground_speed_kt(input: &TotInput) -> Option<f64> {
    input
        .ownship
        .and_then(|own| own.ground_speed_kt)
        .filter(|gs| gs.is_finite() && *gs >= 0.0)
}

/// Predicted time over the point minus `tot`, or `None` without a position or while too slow.
fn predicted_error_s(input: &TotInput, idx: usize, tot_utc_s: i64) -> Option<f64> {
    valid_ownship(input)?;
    let gs = ground_speed_kt(input).filter(|gs| *gs >= MIN_PREDICTION_GS_KT)?;
    let remaining_nm = remaining_distance_nm(input, idx)?;
    let eta_utc_s = input.now_utc_s + remaining_nm * 3_600.0 / gs;
    let error = eta_utc_s - tot_utc_s as f64;
    error.is_finite().then_some(error)
}

/// Distance from the aircraft to the active point and on along the route to `idx`. Without a
/// position it starts where the active leg does. A direct leg needs no special case, because the
/// first part is the straight line to the active point.
fn remaining_distance_nm(input: &TotInput, idx: usize) -> Option<f64> {
    let own = valid_ownship(input).map(|own| LatLon::new(own.latitude_deg, own.longitude_deg));
    let start_idx = match own {
        Some(_) => input.active_index,
        None => input.active_index.saturating_sub(1),
    };
    let legs = idx.checked_sub(start_idx)?.saturating_add(1);
    let on_route = input
        .route
        .iter()
        .skip(start_idx)
        .take(legs)
        .map(|point| LatLon::new(point.latitude_deg, point.longitude_deg));
    let path: Vec<LatLon> = own.into_iter().chain(on_route).collect();
    let sphere = Sphere::new(input.body_radius_meters);
    let length_nm: f64 = path
        .iter()
        .zip(path.iter().skip(1))
        .map(|(a, b)| sphere.distance_nm(*a, *b))
        .sum();
    length_nm.is_finite().then_some(length_nm)
}

#[cfg(test)]
mod tests;
