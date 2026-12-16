//! Spherical haversine distance, true initial bearing, and great-circle arc sampling.

use serde::{Deserialize, Serialize};

const METRES_PER_NM: f64 = 1_852.0;

/// Distance and true initial bearing between two surface coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteLegMetrics {
    /// Great-circle surface distance in metres.
    pub distance_meters: f64,
    /// Initial true course in `[0, 360)` degrees.
    pub initial_bearing_true_deg: f64,
}

impl RouteLegMetrics {
    /// Surface distance converted to international nautical miles (`1,852 m/NM`).
    #[must_use]
    pub fn distance_nautical_miles(self) -> f64 {
        self.distance_meters / METRES_PER_NM
    }
}

/// Computes haversine distance and true initial bearing between `(lat1, lon1)` and `(lat2, lon2)`.
#[must_use]
pub fn compute_leg_metrics(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    radius_meters: f64,
) -> RouteLegMetrics {
    let phi1 = lat1_deg.to_radians();
    let phi2 = lat2_deg.to_radians();
    let d_phi = (lat2_deg - lat1_deg).to_radians();
    let d_lam = (lon2_deg - lon1_deg).to_radians();
    let sin_half_phi = (d_phi * 0.5).sin();
    let sin_half_lam = (d_lam * 0.5).sin();
    let a = (sin_half_phi * sin_half_phi + phi1.cos() * phi2.cos() * sin_half_lam * sin_half_lam)
        .clamp(0.0, 1.0);
    let central = 2.0 * a.sqrt().atan2((1.0 - a).max(0.0).sqrt());
    let y = d_lam.sin() * phi2.cos();
    let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * d_lam.cos();
    let mut brg = y.atan2(x).to_degrees();
    if brg < 0.0 {
        brg += 360.0;
    }
    RouteLegMetrics {
        distance_meters: radius_meters.max(1.0) * central,
        initial_bearing_true_deg: brg,
    }
}

/// Samples intermediate `[lat_deg, lon_deg]` points along the shortest great-circle arc.
///
/// Always includes the exact start and end coordinates as first and last elements.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn great_circle_samples(
    from_lat_deg: f64,
    from_lon_deg: f64,
    to_lat_deg: f64,
    to_lon_deg: f64,
    radius_meters: f64,
    step_nm: f64,
    min_steps: usize,
    max_steps: usize,
) -> Vec<[f64; 2]> {
    let leg_nm = compute_leg_metrics(
        from_lat_deg,
        from_lon_deg,
        to_lat_deg,
        to_lon_deg,
        radius_meters,
    )
    .distance_nautical_miles();
    let max_clamped = max_steps.max(1);
    let min_clamped = min_steps.min(max_clamped).max(1);
    let raw_steps = (leg_nm / step_nm.max(0.1)).ceil() as usize;
    let steps = raw_steps.clamp(min_clamped, max_clamped);
    let mut result = Vec::with_capacity(steps.wrapping_add(1));

    let u1_lat = from_lat_deg.to_radians();
    let u1_lon = from_lon_deg.to_radians();
    let u2_lat = to_lat_deg.to_radians();
    let u2_lon = to_lon_deg.to_radians();
    let (p1x, p1y, p1z) = (
        u1_lat.cos() * u1_lon.cos(),
        u1_lat.cos() * u1_lon.sin(),
        u1_lat.sin(),
    );
    let (p2x, p2y, p2z) = (
        u2_lat.cos() * u2_lon.cos(),
        u2_lat.cos() * u2_lon.sin(),
        u2_lat.sin(),
    );
    let dot = (p1x * p2x + p1y * p2y + p1z * p2z).clamp(-1.0, 1.0);
    let omega = dot.acos();
    let sin_omega = omega.sin();

    result.push([from_lat_deg, from_lon_deg]);
    for s in 1..steps {
        let t = (s as f64) / (steps as f64);
        let (vx, vy, vz) = if sin_omega < 1e-6 {
            let lx = p1x * (1.0 - t) + p2x * t;
            let ly = p1y * (1.0 - t) + p2y * t;
            let lz = p1z * (1.0 - t) + p2z * t;
            let inv_l = 1.0 / (lx * lx + ly * ly + lz * lz).sqrt().max(1e-9);
            (lx * inv_l, ly * inv_l, lz * inv_l)
        } else {
            let w1 = ((1.0 - t) * omega).sin() / sin_omega;
            let w2 = (t * omega).sin() / sin_omega;
            (
                p1x * w1 + p2x * w2,
                p1y * w1 + p2y * w2,
                p1z * w1 + p2z * w2,
            )
        };
        let lat = vz.clamp(-1.0, 1.0).asin().to_degrees();
        let lon = vy.atan2(vx).to_degrees();
        result.push([lat, lon]);
    }
    result.push([to_lat_deg, to_lon_deg]);
    result
}
