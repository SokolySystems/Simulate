//! The receiver's own state and the traffic it hears.

use sim_atmosphere::AtmosphereField;
use sim_geo::{Geodetic, UtcTime};
use sim3x_avionics::earth::FEET_PER_METRE;
use sim3x_avionics::sensed::{DataLink, ReceiverState, Traffic};

/// What the receiver says of itself. Without a position of its own it cannot place what it
/// hears; a ground station is in reach when its weather is.
pub(crate) fn receiver(works: bool, has_fix: bool, hears_ground: bool) -> DataLink {
    let state = match (works, has_fix) {
        (false, _) => ReceiverState::Failed,
        (true, false) => ReceiverState::Unavailable,
        (true, true) => ReceiverState::Operating,
    };
    DataLink {
        state,
        uplink: hears_ground,
        // The simulator does not say where its ground stations are.
        stations: Vec::new(),
    }
}

/// Gives every aircraft that is known only by its height the pressure altitude its
/// transponder measures in `air` there.
pub(crate) fn transponding(
    mut traffic: Vec<Traffic>,
    utc_s: f64,
    air: Option<&dyn AtmosphereField>,
) -> Vec<Traffic> {
    let utc = UtcTime::from_unix_seconds(utc_s);
    let measured = |other: &Traffic| {
        let height_m = other.geometric_ft? / FEET_PER_METRE;
        let at = Geodetic::from_degrees(other.at.lat_deg, other.at.lon_deg, height_m);
        let sample = air?.sample(&at, utc).ok()?;
        Some(sample.pressure_altitude_m() * FEET_PER_METRE)
    };
    for other in &mut traffic {
        other.altitude_ft = other.altitude_ft.or_else(|| measured(other));
    }
    traffic
}
