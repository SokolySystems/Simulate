//! Sample the moving door triangles against a conservative tire cylinder.
use glam::{DMat4, DQuat, DVec3, Vec3};

use super::triangles;
use crate::{P38GearPose, p38g_mesh_prims};

#[test]
fn tires_clear_the_open_door_shells_at_sampled_gear_positions() {
    let prims = p38g_mesh_prims();
    for (wheel, bay) in [
        ("NoseWheel", "NoseBay"),
        ("WheelLeft", "MainBayLeft"),
        ("WheelRight", "MainBayRight"),
    ] {
        let wheel = prims
            .iter()
            .find(|p| p.prim_path == format!("/P38g/Gear/{wheel}"))
            .unwrap();
        let tread = format!("{}Tread", wheel.prim_path);
        let (width, radius) = prims
            .iter()
            .filter(|part| part.prim_path == wheel.prim_path || part.prim_path == tread)
            .flat_map(|part| &part.vertices)
            .map(|v| Vec3::from_array(v.position).as_dvec3())
            .fold((0.0_f64, 0.0_f64), |(width, radius), p| {
                (width.max(p.x.abs()), radius.max(p.y.hypot(p.z)))
            });
        for door in prims
            .iter()
            .filter(|p| p.prim_path.contains(&format!("/{bay}/GearDoor")))
        {
            let hinge = door.custom_hinge_axis.unwrap();
            let local = door.rest_to_aircraft.inverse();
            let tris = triangles(door);
            // The door has finished opening before the leg swings; the separate
            // stowed check covers the closed-door endpoint.
            for step in 16..=100 {
                let extension = f64::from(step) / 100.0;
                let pose = P38GearPose {
                    extension,
                    compression_m: [0.0; 3],
                    phase_rad: [0.0; 3],
                    steer_rad: 0.0,
                };
                let inv_wheel =
                    (wheel.rest_to_aircraft * pose.delta(&wheel.prim_path).unwrap()).inverse();
                let rotation = DMat4::from_quat(DQuat::from_scaled_axis(
                    hinge * P38GearPose::door_fraction(extension),
                ));
                let door_to_wheel = inv_wheel * door.rest_to_aircraft * rotation * local;
                for triangle in &tris {
                    let corners = triangle.map(|p| door_to_wheel.transform_point3(p.as_dvec3()));
                    let distance = slab_radius(corners, width);
                    assert!(
                        distance > radius,
                        "{} at {extension:.2}: tire bound overlaps door by {:.2} mm",
                        door.prim_path,
                        (radius - distance) * 1000.0
                    );
                }
            }
        }
    }
}

fn clip_x(poly: &[DVec3], bound: f64, sign: f64) -> Vec<DVec3> {
    let mut clipped = Vec::new();
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let a_in = sign * (a.x - bound) <= 0.0;
        let b_in = sign * (b.x - bound) <= 0.0;
        if a_in {
            clipped.push(a);
        }
        if a_in != b_in {
            clipped.push(a.lerp(b, (bound - a.x) / (b.x - a.x)));
        }
    }
    clipped
}

fn slab_radius(corners: [DVec3; 3], width: f64) -> f64 {
    // Clip to the tire's axial width, then take the closest point to the
    // axle in the resulting polygon's 2-D projection.
    if corners.iter().all(|p| p.x > width) || corners.iter().all(|p| p.x < -width) {
        return f64::INFINITY;
    }
    let poly = clip_x(&clip_x(&corners, width, 1.0), -width, -1.0);
    let (mut pos, mut neg) = (false, false);
    let mut closest = f64::INFINITY;
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let (a, b) = (a.with_x(0.0), b.with_x(0.0));
        let side = a.cross(b).x;
        pos |= side > 1e-12;
        neg |= side < -1e-12;
        let edge = b - a;
        let t = (-a.dot(edge) / edge.length_squared().max(1e-20)).clamp(0.0, 1.0);
        closest = closest.min((a + edge * t).length());
    }
    if pos != neg { 0.0 } else { closest }
}
