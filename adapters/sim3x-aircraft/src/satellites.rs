//! The navigation satellites in view: a nominal constellation of six planes on circular
//! orbits, for the display's satellite page.

use glam::{DMat3, DVec3};
use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};
use sim3x_avionics::sensed::Satellite;

const PLANES: u8 = 6;
const PER_PLANE: u8 = 5;
const ORBIT_RADIUS_M: f64 = 26_559_700.0;
const INCLINATION_DEG: f64 = 55.0;
/// Half a sidereal day: every satellite passes the same ground track again each day.
const PERIOD_S: f64 = 43_082.05;
const SIDEREAL_DAY_S: f64 = 86_164.1;
/// Below this elevation the receiver does not use a satellite, degrees.
const MASK_DEG: f64 = 7.5;

/// The satellites above the horizon of `antenna` at `utc_s`, in order of their numbers.
/// Without a `fix` the receiver hears them and uses none.
pub(crate) fn in_view(antenna: Geodetic, utc_s: f64, fix: bool) -> Vec<Satellite> {
    let here = geodetic_to_ecef(&antenna);
    let frame = LocalFrame::at(&antenna);
    (0..PLANES * PER_PLANE)
        .filter_map(|index| {
            let sight = frame.ecef_to_ned_vector(position_ecef(index, utc_s) - here);
            let elevation_deg = (-sight.z / sight.length()).asin().to_degrees();
            (elevation_deg > 0.0).then(|| Satellite {
                prn: index + 1,
                elevation_deg: elevation_deg as f32,
                azimuth_deg: sight.y.atan2(sight.x).to_degrees().rem_euclid(360.0) as f32,
                signal: (0.25 + 0.7 * elevation_deg.to_radians().sin()) as f32,
                used: fix && elevation_deg >= MASK_DEG,
            })
        })
        .collect()
}

fn position_ecef(index: u8, utc_s: f64) -> DVec3 {
    let (plane, slot) = (f64::from(index / PER_PLANE), f64::from(index % PER_PLANE));
    let turn = std::f64::consts::TAU;
    // Neighbouring planes are staggered so that the gaps of one lie beside the
    // satellites of the next.
    let phase = turn * (slot / f64::from(PER_PLANE) + plane * 0.11 + utc_s / PERIOD_S);
    let node = turn * (plane / f64::from(PLANES) - utc_s / SIDEREAL_DAY_S);
    let (sin, cos) = phase.sin_cos();
    let in_plane = DVec3::new(cos, sin, 0.0) * ORBIT_RADIUS_M;
    DMat3::from_rotation_z(node) * DMat3::from_rotation_x(INCLINATION_DEG.to_radians()) * in_plane
}
