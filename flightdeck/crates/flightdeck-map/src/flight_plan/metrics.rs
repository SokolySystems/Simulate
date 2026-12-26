//! Points along a leg as the map draws it, and the change between true and magnetic courses.

use great_circle::{Arc, LatLon, METRES_PER_NM, Sphere};

/// How finely a leg is divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegDivision {
    /// Longest part, nautical miles, while the number of parts allows it.
    pub longest_nm: f64,
    /// Smallest number of parts.
    pub min_parts: usize,
    /// Largest number of parts.
    pub max_parts: usize,
}

/// Divides the shortest way between two places into equal parts and returns their ends, from
/// `from` to `to` themselves.
#[must_use]
pub fn divide_leg(sphere: Sphere, from: LatLon, to: LatLon, division: LegDivision) -> Vec<LatLon> {
    let arc = Arc::between(from, to);
    let max_parts = division.max_parts.max(1);
    let min_parts = division.min_parts.clamp(1, max_parts);
    let longest_rad = sphere.angle_rad(division.longest_nm.max(0.1) * METRES_PER_NM);
    let parts = ((arc.length_rad() / longest_rad).ceil() as usize).clamp(min_parts, max_parts);
    let part_rad = arc.length_rad() / parts as f64;
    let mut ends = Vec::with_capacity(parts.wrapping_add(1));
    ends.push(from);
    ends.extend((1..parts).map(|part| arc.at(part_rad * part as f64)));
    ends.push(to);
    ends
}

/// Returns WMM2025 magnetic declination in degrees (East positive, so `mag = true - variation`).
#[must_use]
pub fn approx_magnetic_variation_deg(lat_deg: f64, lon_deg: f64) -> f64 {
    flightdeck_ownship::planet::earth_mag_var_east_deg(lat_deg, lon_deg, 0.0)
}

/// Converts a bearing from magnetic to true north, `0.0..360.0`, given the variation east.
#[must_use]
pub fn magnetic_to_true_deg(magnetic_deg: f64, variation_east_deg: f64) -> f64 {
    wrap_bearing_deg(magnetic_deg + variation_east_deg)
}

/// Converts a bearing from true to magnetic north, `0.0..360.0`, given the variation east.
#[must_use]
pub fn true_to_magnetic_deg(true_deg: f64, variation_east_deg: f64) -> f64 {
    wrap_bearing_deg(true_deg - variation_east_deg)
}

fn wrap_bearing_deg(bearing_deg: f64) -> f64 {
    let wrapped = bearing_deg.rem_euclid(360.0);
    // `rem_euclid` rounds up to the modulus for a tiny negative input.
    if wrapped >= 360.0 { 0.0 } else { wrapped }
}

#[cfg(test)]
mod tests;
