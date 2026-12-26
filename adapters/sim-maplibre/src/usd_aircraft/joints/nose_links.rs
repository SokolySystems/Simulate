//! C172S torque link followers in the unspun, travelling fork frame.
//! Pin locations in metres from vehicles/c172s/tools/skin_nose_gear.py.

use glam::{DMat4, DVec3};

const LOWER: DVec3 = DVec3::new(0., -0.1052, 0.2183);
const UPPER: DVec3 = DVec3::new(0., -0.1343, 0.3324);
const KNEE: DVec3 = DVec3::new(0., -0.224, 0.248);
const LOADED: f64 = 0.053;
const RAKE: f64 = 15. / 65.4;

fn slide(travel: f64) -> DVec3 {
    DVec3::new(0., RAKE, -1.) * travel
}

/// Intersect the two link circles, retaining the aft branch at both stops.
fn pins(travel: f64) -> (DVec3, DVec3) {
    let upper = UPPER + slide(travel - LOADED);
    let axis = upper - LOWER;
    let h = axis.length();
    let r2 = KNEE.distance_squared(LOWER);
    let along = (r2 - KNEE.distance_squared(UPPER) + h * h) / (2. * h);
    let aft = (r2 - along * along).max(0.).sqrt();
    (
        upper,
        LOWER + (axis * along + DVec3::X.cross(axis) * aft) / h,
    )
}

fn follow(base: DVec3, start: DVec3, end: DVec3, tip: DVec3) -> DMat4 {
    let a = start - base;
    let b = tip - end;
    let angle = a.cross(b).x.atan2(a.dot(b));
    DMat4::from_translation(end) * DMat4::from_rotation_x(angle) * DMat4::from_translation(-base)
}

/// Additional local motion after the shared nose steering and travel transform.
pub(super) fn delta(path: &str, travel: f64) -> DMat4 {
    let Some(part) = path.strip_prefix("/C172/LandingGear/NoseWheel/Carrier/") else {
        return DMat4::IDENTITY;
    };
    if part.starts_with("Slider/") {
        return DMat4::from_translation(slide(travel));
    }
    if !part.starts_with("LowerLink/") && !part.starts_with("UpperLink/") {
        return DMat4::IDENTITY;
    }
    let (base, start) = pins(0.);
    let (upper, tip) = pins(travel);
    if part.starts_with("LowerLink/") {
        follow(LOWER, start, LOWER, tip)
    } else {
        follow(base, start, upper, tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_close_under_steering_and_stroke() {
        let (a, k) = pins(0.);
        for t in [0., LOADED, 0.120] {
            for yaw in [0_f64, 10., -10., 30., -30.] {
                let fork = DMat4::from_translation(t * DVec3::Z)
                    * DMat4::from_rotation_z(-yaw.to_radians());
                let pose = |leaf| {
                    fork * delta(
                        &format!("/C172/LandingGear/NoseWheel/Carrier/{leaf}/WhitePaint"),
                        t,
                    )
                };
                let u = pose("UpperLink");
                let l = pose("LowerLink");
                let s = pose("Slider");
                assert!(u.transform_point3(k).distance(l.transform_point3(k)) < 1e-10);
                assert!(u.transform_point3(a).distance(s.transform_point3(a)) < 1e-10);
                assert!(
                    l.transform_point3(LOWER)
                        .distance(fork.transform_point3(LOWER))
                        < 1e-10
                );
            }
        }
    }
}
