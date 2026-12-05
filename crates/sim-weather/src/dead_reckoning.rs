//! Wind-triangle solver, crosswind/headwind components, and multi-leg 4D
//! dead-reckoning navigation log (`NavLog`) driven by live winds aloft.

use glam::DVec3;
use sim_atmosphere::AtmosphereField;
use sim_geo::{Geodetic, UtcTime};

use crate::WeatherError;

const KNOTS_PER_M_S: f64 = 1.943_844_492_440_6;
const METRES_PER_NM: f64 = 1_852.0;

/// Exact E6B wind-triangle solution for one leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindTriangleSolution {
    /// True course, degrees (`0..360`).
    pub true_course_deg: f64,
    /// True heading to steer to maintain course, degrees (`0..360`).
    pub true_heading_deg: f64,
    /// Wind correction angle (`true_heading - true_course`, signed `-180..=180`), degrees.
    pub wind_correction_deg: f64,
    /// Groundspeed, knots.
    pub groundspeed_kt: f64,
    /// Headwind component (`> 0` headwind, `< 0` tailwind), knots.
    pub headwind_kt: f64,
    /// Crosswind component (`> 0` wind from right, `< 0` wind from left), knots.
    pub crosswind_kt: f64,
}

/// Solves the E6B wind triangle for `true_course_deg`, `tas_kt`, and `wind_ned_m_s` (toward).
#[must_use]
pub fn solve_wind_triangle(
    true_course_deg: f64,
    tas_kt: f64,
    wind_ned_m_s: DVec3,
) -> WindTriangleSolution {
    let tc = true_course_deg.to_radians();
    let course_u = DVec3::new(libm::cos(tc), libm::sin(tc), 0.0);
    let right_u = DVec3::new(-libm::sin(tc), libm::cos(tc), 0.0);
    let wind_kt = DVec3::new(wind_ned_m_s.x, wind_ned_m_s.y, 0.0) * KNOTS_PER_M_S;

    // Crosswind pushing aircraft right of track requires crabbing left (negative WCA).
    let cross_toward_right = wind_kt.dot(right_u);
    let crosswind_kt = -cross_toward_right;
    let tailwind_kt = wind_kt.dot(course_u);
    let headwind_kt = -tailwind_kt;

    let tas = tas_kt.max(1.0);
    let ratio = (-cross_toward_right / tas).clamp(-0.99, 0.99);
    let wca_rad = libm::asin(ratio);
    let groundspeed_kt = (tas * libm::cos(wca_rad) + tailwind_kt).max(0.5);
    let true_heading_deg = (true_course_deg + wca_rad.to_degrees()).rem_euclid(360.0);
    WindTriangleSolution {
        true_course_deg: true_course_deg.rem_euclid(360.0),
        true_heading_deg,
        wind_correction_deg: wca_rad.to_degrees(),
        groundspeed_kt,
        headwind_kt,
        crosswind_kt,
    }
}

/// One dead-reckoning navigation waypoint at a planned cruising altitude.
#[derive(Debug, Clone, PartialEq)]
pub struct DeadReckoningWaypoint {
    /// Waypoint name (`KDOV`, `SIE`, `KWWD`, etc.).
    pub name: String,
    /// Geodetic position (height is planned true altitude MSL, metres).
    pub position: Geodetic,
}

/// Computed dead-reckoning leg from `from` to `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct DeadReckoningLeg {
    /// Origin waypoint name.
    pub from: String,
    /// Destination waypoint name.
    pub to: String,
    /// Great-circle leg distance, nautical miles.
    pub distance_nm: f64,
    /// Mid-leg sampled wind-triangle solution.
    pub wind_solution: WindTriangleSolution,
    /// Estimated time enroute, seconds.
    pub ete_s: f64,
    /// Mid-leg outside air temperature, °C.
    pub oat_c: f64,
    /// Mid-leg density altitude, feet.
    pub density_altitude_ft: f64,
    /// True minus indicated altitude at standard 1013.25 setting ("High-to-Cold" check), feet.
    pub altimetry_error_ft: f64,
}

/// Plans a multi-leg dead-reckoning route by sampling `field` at each leg's midpoint & ETA.
pub fn plan_dead_reckoning_route<A: AtmosphereField>(
    field: &A,
    waypoints: &[DeadReckoningWaypoint],
    tas_kt: f64,
    departure_utc: UtcTime,
) -> Result<Vec<DeadReckoningLeg>, WeatherError> {
    let mut legs = Vec::new();
    let mut current_utc = departure_utc;
    for pair in waypoints.windows(2) {
        let [a, b] = pair else {
            continue;
        };
        let (tc_deg, dist_nm) = course_and_distance_nm(&a.position, &b.position);
        let mid = Geodetic {
            lat_rad: 0.5 * (a.position.lat_rad + b.position.lat_rad),
            lon_rad: 0.5 * (a.position.lon_rad + b.position.lon_rad),
            height_m: 0.5 * (a.position.height_m + b.position.height_m),
        };
        let est_mid_s = (dist_nm / tas_kt.max(1.0)) * 1_800.0;
        let sample = field.sample(&mid, current_utc.advanced_by(est_mid_s))?;
        let wind_solution = solve_wind_triangle(tc_deg, tas_kt, sample.wind_ned_m_s);
        let ete_s = (dist_nm / wind_solution.groundspeed_kt.max(1.0)) * 3_600.0;
        let true_ft = mid.height_m / 0.3048;
        let pa_ft = sample.pressure_altitude_m() / 0.3048;
        legs.push(DeadReckoningLeg {
            from: a.name.clone(),
            to: b.name.clone(),
            distance_nm: dist_nm,
            wind_solution,
            ete_s,
            oat_c: sample.temperature_k - 273.15,
            density_altitude_ft: sample.density_altitude_m() / 0.3048,
            altimetry_error_ft: true_ft - pa_ft,
        });
        current_utc = current_utc.advanced_by(ete_s);
    }
    Ok(legs)
}

fn course_and_distance_nm(a: &Geodetic, b: &Geodetic) -> (f64, f64) {
    let dlat = b.lat_rad - a.lat_rad;
    let dlon = b.lon_rad - a.lon_rad;
    let mean_lat = 0.5 * (a.lat_rad + b.lat_rad);
    let dn = dlat * 6_371_000.0;
    let de = dlon * 6_371_000.0 * libm::cos(mean_lat).abs().max(1.0e-4);
    let dist_nm = libm::hypot(dn, de) / METRES_PER_NM;
    let tc_deg = libm::atan2(de, dn).to_degrees().rem_euclid(360.0);
    (tc_deg, dist_nm)
}
