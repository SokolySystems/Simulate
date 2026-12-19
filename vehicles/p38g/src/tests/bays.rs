//! The open landing-gear bays and their doors, measured on the built mesh.

mod sweep;

use glam::Vec3;

use crate::bays::{NOSE_BAY, main_bay};
use crate::drawing::{INCH_M, y_to_fs};
use crate::{P38MeshPrim, P38PartRole, p38g_mesh_prims};

fn points(prim: &P38MeshPrim) -> Vec<Vec3> {
    prim.vertices
        .iter()
        .map(|v| {
            prim.rest_to_aircraft
                .transform_point3(Vec3::from(v.position).as_dvec3())
                .as_vec3()
        })
        .collect()
}

fn span(points: &[Vec3], key: impl Fn(&Vec3) -> f32) -> (f32, f32) {
    points
        .iter()
        .map(key)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

/// Each bay has an interior and two doors that, closed, span the bay's stations and its
/// width, and hinge on opposite edges along the airframe's length.
#[test]
fn each_bay_has_two_doors_that_close_its_opening() {
    let prims = p38g_mesh_prims();
    for (path, bay) in [
        ("/P38g/Gondola/NoseBay", NOSE_BAY),
        ("/P38g/Booms/MainBayLeft", main_bay(-1.0)),
        ("/P38g/Booms/MainBayRight", main_bay(1.0)),
    ] {
        assert!(
            prims
                .iter()
                .any(|p| p.prim_path == format!("{path}/BayInterior")),
            "{path} has no interior"
        );
        let doors: Vec<&P38MeshPrim> = prims
            .iter()
            .filter(|p| {
                p.prim_path.starts_with(&format!("{path}/GearDoor"))
                    && !p.prim_path.ends_with("Liner")
            })
            .collect();
        assert_eq!(doors.len(), 2, "{path}");
        let closed: Vec<Vec3> = doors.iter().flat_map(|d| points(d)).collect();
        let (fwd, aft) = span(&closed, |p| y_to_fs(p.y));
        assert!(
            (fwd - bay.fs.0).abs() < 0.1 && (aft - bay.fs.1).abs() < 0.1,
            "{path} doors span FS {fwd:.1}..{aft:.1}"
        );
        let (left, right) = span(&closed, |p| p.x);
        let width_in = (right - left) / INCH_M;
        let opening_in = 2.0 * bay.half_width / INCH_M;
        assert!(
            (width_in - opening_in).abs() < 3.0,
            "{path} doors {width_in:.1} in wide, opening {opening_in:.1} in"
        );
        let hinges: Vec<f64> = doors
            .iter()
            .map(|d| d.custom_hinge_axis.expect("door hinge").y)
            .collect();
        assert!(hinges[0] * hinges[1] < 0.0, "{path} hinges {hinges:?}");
    }
}

/// The openings pass the wheels they house: each is wider than its tyre.
#[test]
fn the_wheels_fit_through_their_bays() {
    let prims = p38g_mesh_prims();
    for (role, bay) in [
        (P38PartRole::NoseWheel, NOSE_BAY),
        (P38PartRole::WheelLeft, main_bay(-1.0)),
        (P38PartRole::WheelRight, main_bay(1.0)),
    ] {
        let tyre: Vec<Vec3> = prims
            .iter()
            .filter(|p| p.role == role)
            .flat_map(points)
            .collect();
        let (left, right) = span(&tyre, |p| p.x);
        assert!(
            left > bay.centre_x - bay.half_width && right < bay.centre_x + bay.half_width,
            "{role:?} tyre {left:.3}..{right:.3} m against a {:.3} m opening at {:.3} m",
            2.0 * bay.half_width,
            bay.centre_x
        );
    }
}

/// The bays lie where the manuals put the gear: the main bay spans the main leg's pivot
/// (station `179 7/8`) and ends inside the forward boom (station 265), with room aft of
/// the pivot for the leg and the 36 in wheel to lie stowed; the nose bay spans the
/// hanging nose wheel's axle.
#[test]
fn the_bays_span_their_gear() {
    use crate::drawing::{MAIN_AXLE_BELOW_FRL_STATIC_IN, NOSE_AXLE_FS_IN};
    const MAIN_PIVOT_FS_IN: f32 = 179.875;
    const FORWARD_BOOM_END_FS_IN: f32 = 265.0;
    let main = main_bay(1.0);
    assert!(main.fs.0 < MAIN_PIVOT_FS_IN && main.fs.1 <= FORWARD_BOOM_END_FS_IN);
    // The stowed wheel's aft edge: the leg no longer than the static axle's depth below
    // the reference line, swung aft about the pivot, plus the tyre's 18 in radius.
    let stowed_aft = MAIN_PIVOT_FS_IN + MAIN_AXLE_BELOW_FRL_STATIC_IN + 18.0;
    assert!(
        main.fs.1 >= stowed_aft - 3.0,
        "{} < {stowed_aft}",
        main.fs.1
    );
    assert!((NOSE_BAY.fs.0..NOSE_BAY.fs.1).contains(&NOSE_AXLE_FS_IN));
}

/// Each leg reaches from inside its bay to its wheel's axle, the main legs from the
/// stated pivot station `179 7/8`, and no leg part is thinner than its photograph shows
/// the oleo (about `4 in` across at the nose, `5 in` at the mains).
#[test]
fn the_legs_run_from_their_bays_to_their_axles() {
    use crate::drawing::{MAIN_AXLE_BELOW_FRL_STATIC_IN, NOSE_AXLE_BELOW_FRL_STATIC_IN, z_to_frl};
    let prims = p38g_mesh_prims();
    for (strut, axle_in, min_width_m) in [
        ("/P38g/Gear/NoseStrut", NOSE_AXLE_BELOW_FRL_STATIC_IN, 0.10),
        (
            "/P38g/Gear/MainLeftStrut",
            MAIN_AXLE_BELOW_FRL_STATIC_IN,
            0.125,
        ),
        (
            "/P38g/Gear/MainRightStrut",
            MAIN_AXLE_BELOW_FRL_STATIC_IN,
            0.125,
        ),
    ] {
        let prim = prims.iter().find(|p| p.prim_path == strut).expect(strut);
        let pts = points(prim);
        let truck = strut.replace("Strut", "Truck");
        let truck = points(prims.iter().find(|p| p.prim_path == truck).expect("truck"));
        // Measure the stub axle end, since the brake drum extends below it.
        let end = if strut.contains("Nose") {
            0.02
        } else {
            0.5 * crate::drawing::MAIN_TREAD_IN * INCH_M + 0.02
        };
        let pin: Vec<_> = truck
            .into_iter()
            .filter(|p| (p.x.abs() - end).abs() < 0.0001 && (z_to_frl(p.z) + axle_in).abs() < 2.0)
            .collect();
        let (low, top) = span(&pin, |p| z_to_frl(p.z));
        assert!(
            ((low + top) * 0.5 + axle_in).abs() < 0.1,
            "{strut}: {low}..{top}"
        );
        let (_, high) = span(&pts, |p| z_to_frl(p.z));
        // The cylinder's upper end, at the pivot (the drag strut ends well aft of it).
        let pivot = prim.rest_to_aircraft.w_axis.truncate().as_vec3();
        assert!(
            z_to_frl(pivot.z) <= high + 0.01,
            "{strut} pivot above its parts"
        );
        let top: Vec<Vec3> = pts
            .iter()
            .copied()
            .filter(|p| (p.z - pivot.z).abs() < 0.01 && (p.y - pivot.y).abs() < 0.1)
            .collect();
        let (left, right) = span(&top, |p| p.x);
        assert!(
            right - left >= min_width_m,
            "{strut} {:.3} m across",
            right - left
        );
        if strut.contains("Main") {
            let pivot_fs = y_to_fs(prim.rest_to_aircraft.w_axis.y as f32);
            assert!(
                (pivot_fs - 179.875).abs() < 0.01,
                "{strut} pivots at FS {pivot_fs}"
            );
        }
    }
}

/// Open, each door hangs straight under its hinge: turned through the angle its hinge
/// axis carries, its free edge is below the hinge line, not out to the side.
#[test]
fn open_doors_hang_under_their_hinges() {
    let prims = p38g_mesh_prims();
    let doors: Vec<&P38MeshPrim> = prims
        .iter()
        .filter(|p| p.prim_path.contains("/GearDoor") && !p.prim_path.ends_with("Liner"))
        .collect();
    assert_eq!(doors.len(), 6);
    for door in doors {
        let axis = door.custom_hinge_axis.expect("hinge");
        let turn = glam::DMat4::from_quat(glam::DQuat::from_scaled_axis(axis));
        let mut ends = [false; 2];
        for point in door
            .vertices
            .iter()
            .map(|v| Vec3::from(v.position).as_dvec3())
            .filter(|v| v.x.abs() < 1e-5)
        {
            assert!(turn.transform_point3(point).distance(point) < 1e-5);
            ends[0] |= point.y < -0.7;
            ends[1] |= point.y > 0.7;
        }
        assert_eq!(ends, [true, true]);
        // Vertices are authored about the hinge at the door's middle; the free edge there
        // is the farthest from the hinge line.
        let across = |p: &glam::DVec3| p.x.hypot(p.z);
        let free = door
            .vertices
            .iter()
            .map(|v| turn.transform_point3(Vec3::from(v.position).as_dvec3()))
            .filter(|p| p.y.abs() < 0.2)
            .max_by(|a, b| across(a).total_cmp(&across(b)))
            .expect("door vertices");
        assert!(
            free.z < 0.0 && free.x.abs() < 0.35 * free.z.abs(),
            "{} hangs to {free:.3}",
            door.prim_path
        );
    }
}

fn triangle_height([a, b, c]: &[Vec3; 3], p: Vec3) -> Option<f32> {
    let (u, v, w) = (*b - *a, *c - *a, p - *a);
    let den = u.cross(v).z;
    if den.abs() < 1e-10 {
        return None;
    }
    let s = w.cross(v).z / den;
    let t = u.cross(w).z / den;
    (s >= -1e-4 && t >= -1e-4 && s + t <= 1.0001).then_some(a.z + u.z * s + v.z * t)
}

fn triangles(p: &P38MeshPrim) -> Vec<[Vec3; 3]> {
    let vertices = points(p);
    p.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.map(|idx| vertices[idx as usize]))
        .collect()
}

#[test]
fn stowed_tyres_clear_the_closed_doors_and_the_well_roof() {
    let prims = p38g_mesh_prims();
    let pose = crate::P38GearPose {
        extension: 0.0,
        compression_m: [0.0; 3],
        phase_rad: [0.0; 3],
        steer_rad: 0.0,
    };
    for (wheel, bay) in [
        ("NoseWheel", "NoseBay"),
        ("NoseWheelTread", "NoseBay"),
        ("WheelLeft", "MainBayLeft"),
        ("WheelRight", "MainBayRight"),
    ] {
        let p = prims
            .iter()
            .find(|p| p.prim_path == format!("/P38g/Gear/{wheel}"))
            .expect("wheel");
        let world = p.rest_to_aircraft * pose.delta(&p.prim_path).expect("wheel joint");
        let mut skins = vec![("GearDoor", 1.0), ("BayInterior", -1.0)];
        if bay.starts_with("Main") {
            skins.push(("UpperOlive", -1.0));
        }
        for (name, dir) in skins {
            let mesh: Vec<_> = prims
                .iter()
                .filter(|p| {
                    if name == "UpperOlive" {
                        p.prim_path == "/P38g/Booms/UpperOlive"
                    } else {
                        p.prim_path.contains(&format!("/{bay}/{name}"))
                    }
                })
                .flat_map(triangles)
                .collect();
            let mut closest = (f32::INFINITY, Vec3::ZERO);
            for v in &p.vertices {
                let pt = world
                    .transform_point3(Vec3::from(v.position).as_dvec3())
                    .as_vec3();
                let gap = mesh
                    .iter()
                    .filter_map(|tri| triangle_height(tri, pt))
                    .map(|z| (pt.z - z) * dir)
                    .min_by(f32::total_cmp)
                    .unwrap_or(f32::NEG_INFINITY);
                if gap < closest.0 {
                    closest = (gap, pt);
                }
            }
            let limit = if bay == "NoseBay" { 0.005 } else { 0.001 };
            assert!(closest.0 > limit, "{wheel} vs {name} {closest:?}");
        }
    }
}

#[test]
fn each_tyre_curves_continuously_from_the_bead_over_the_shoulder() {
    let prims = p38g_mesh_prims();
    for name in ["NoseWheel", "WheelLeft", "WheelRight"] {
        let tyre = prims.iter().find(|p| p.prim_path.ends_with(name)).unwrap();
        let centre = tyre.rest_to_aircraft.w_axis.truncate().as_vec3();
        let radius = |p: &Vec3| (p.y - centre.y).hypot(p.z - centre.z);
        let (_, outer) = span(&points(tyre), radius);
        for tri in triangles(tyre) {
            let (lo, hi) = span(&tri, radius);
            assert!(hi - lo < outer * 0.12, "{name} jumps from {lo} to {hi} m");
        }
    }
}

#[test]
fn the_nose_tread_passes_under_the_trim_stand_at_any_phase() {
    let parts = p38g_mesh_prims();
    let tyre = parts
        .iter()
        .find(|p| p.prim_path.ends_with("/NoseWheelTread"))
        .unwrap();
    // Sample a pitch of the blocks at the crown. The closest approach
    // moves across the shoulder as the wheel stops at a different angle.
    for i in 0..24 {
        let angle = f64::from(i) * std::f64::consts::TAU / (24. * 24.);
        let pose = crate::P38GearPose {
            extension: 0.0,
            compression_m: [0.; 3],
            phase_rad: [angle, 0., 0.],
            steer_rad: 0.,
        };
        let world = tyre.rest_to_aircraft * pose.delta(&tyre.prim_path).unwrap();
        for v in &tyre.vertices {
            let pt = world
                .transform_point3(Vec3::from(v.position).as_dvec3())
                .as_vec3();
            if (0.28..0.46).contains(&pt.y) {
                let gap = crate::bays::nose_well_roof(pt.x, pt.y) - pt.z;
                assert!(gap > 0.005, "{angle} rad at {pt:?}, roof gap {gap}");
            }
        }
    }
}

#[test]
fn each_door_has_a_liner_sharing_its_hinge_but_not_its_paint() {
    let prims = p38g_mesh_prims();
    let outer = prims
        .iter()
        .filter(|p| p.prim_path.contains("/GearDoor") && !p.prim_path.ends_with("Liner"));
    assert_eq!(outer.clone().count(), 6);
    for door in outer {
        let liner = prims
            .iter()
            .find(|p| p.prim_path == format!("{}Liner", door.prim_path))
            .expect("door liner");
        assert!(!door.double_sided && !liner.double_sided);
        assert_eq!(door.rest_to_aircraft, liner.rest_to_aircraft);
        assert_eq!(door.custom_hinge_axis, liner.custom_hinge_axis);
        assert!(crate::P38Skin::paints(&door.prim_path));
        assert!(!crate::P38Skin::paints(&liner.prim_path));
        // The first grid is the reversed face, with its edges bridged back to the skin.
        assert!(liner.vertices.len() > door.vertices.len());
        for (outside, inside) in door.vertices.iter().zip(&liner.vertices) {
            let offset = Vec3::from(inside.position) - Vec3::from(outside.position);
            assert!((offset - 0.0006 * Vec3::Z).length() < 1e-6);
            assert!(Vec3::from(outside.normal).dot(Vec3::from(inside.normal)) < -0.99);
        }
    }
}
