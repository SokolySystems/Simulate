use glam::{DMat4, Vec3};

use super::{apply_baked, bake, bake_across, baked_table, baked_table_compact, bounding_radius};
use crate::{PartRole, PbrMaterial, UsdMeshPart, UsdMeshVertex};

fn part_from(triangles: &[[Vec3; 3]], normal: Vec3) -> UsdMeshPart {
    let vertices = triangles
        .iter()
        .flatten()
        .map(|p| UsdMeshVertex {
            position: p.to_array(),
            normal: normal.to_array(),
            uv: [0.0, 0.0],
            occlusion: 1.0,
            tangent: crate::UsdMeshVertex::NO_TANGENT,
            window: crate::WindowLight::NONE,
        })
        .collect::<Vec<_>>();
    UsdMeshPart {
        prim_path: "/Test".to_owned(),
        role: PartRole::CabinExterior,
        material: PbrMaterial::default(),
        double_sided: false,
        rest_to_aircraft: DMat4::IDENTITY,
        custom_hinge_axis: None,
        needle_channel: None,
        control_joints: Vec::new(),
        detail: crate::usd_aircraft::SurfaceDetail::default(),
        surface: crate::usd_aircraft::PartSurface::Material,
        indices: (0..vertices.len() as u32).collect(),
        vertices,
    }
}

/// A 4 m floor with sample points near and far from a 1 m wall standing on it.
fn floor_and_wall() -> Vec<UsdMeshPart> {
    let floor = part_from(
        &[
            [
                Vec3::new(-2.0, -2.0, 0.0),
                Vec3::new(2.0, -2.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
            ],
            [
                Vec3::new(-2.0, -2.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::new(-2.0, 2.0, 0.0),
            ],
        ],
        Vec3::Z,
    );
    let wall = part_from(
        &[
            [
                Vec3::new(0.0, -2.0, 0.0),
                Vec3::new(0.0, 2.0, 0.0),
                Vec3::new(0.0, 2.0, 1.0),
            ],
            [
                Vec3::new(0.0, -2.0, 0.0),
                Vec3::new(0.0, 2.0, 1.0),
                Vec3::new(0.0, -2.0, 1.0),
            ],
        ],
        Vec3::NEG_X,
    );
    let probes = part_from(
        &[[
            Vec3::new(-0.05, 0.0, 0.0),
            Vec3::new(-1.9, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
        ]],
        Vec3::Z,
    );
    vec![floor, wall, probes]
}

#[test]
fn a_corner_is_darker_than_open_floor() {
    let mut parts = floor_and_wall();
    bake(&mut parts);
    let probes = &parts[2].vertices;
    let (corner, open) = (probes[0].occlusion, probes[1].occlusion);
    assert!(corner < 0.75, "corner {corner}");
    assert!(open > 0.97, "open {open}");
    assert!(corner < probes[2].occlusion && probes[2].occlusion <= open);
}

/// Two points under open sky at ground level, the first below a wing `height` metres up.
fn under_a_wing(height: f32) -> Vec<UsdMeshPart> {
    let corner = |x: f32, y: f32| Vec3::new(x, y, height);
    let wing = part_from(
        &[
            [corner(-3.0, -3.0), corner(3.0, 3.0), corner(3.0, -3.0)],
            [corner(-3.0, -3.0), corner(-3.0, 3.0), corner(3.0, 3.0)],
        ],
        Vec3::NEG_Z,
    );
    let points = [Vec3::ZERO, Vec3::X * 40.0, Vec3::Y * 40.0];
    vec![wing, part_from(&[points], Vec3::Z)]
}

#[test]
fn a_wing_far_overhead_hides_sky_without_darkening() {
    let hidden = |v: &UsdMeshVertex| (f32::from(v.window.to_bytes()[0]) / 255.0).powi(2);
    let mut parts = under_a_wing(3.0);
    bake(&mut parts);
    let [below, beside, _] = parts[1].vertices[..] else {
        panic!("three points");
    };
    assert!(below.occlusion > 0.99, "{}", below.occlusion);
    // A 6 m square 3 m up covers just over half of the cosine-weighted sky.
    assert!((0.45..0.65).contains(&hidden(&below)), "{}", hidden(&below));
    assert!(hidden(&beside) < 0.02, "{}", hidden(&beside));
    // Close by, the same wing darkens instead of hiding.
    let mut parts = under_a_wing(0.05);
    bake(&mut parts);
    let near = parts[1].vertices[0];
    assert!(near.occlusion < 0.1, "{}", near.occlusion);
    assert!(hidden(&near) < 0.15, "{}", hidden(&near));
}

#[test]
fn a_compact_table_brings_back_both_values() {
    let mut baked = under_a_wing(3.0);
    bake(&mut baked);
    let mut parts = under_a_wing(3.0);
    assert!(apply_baked(&mut parts, &baked_table_compact(&baked)));
    for (a, b) in baked.iter().zip(&parts) {
        for (a, b) in a.vertices.iter().zip(&b.vertices) {
            assert!((a.occlusion - b.occlusion).abs() < 1e-4);
            assert_eq!(a.window, b.window);
        }
    }
}

#[test]
fn a_convex_hull_never_occludes_itself() {
    let mut parts = vec![part_from(
        &[[
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ]],
        Vec3::Z,
    )];
    bake(&mut parts);
    assert!(parts[0].vertices.iter().all(|v| v.occlusion == 1.0));
    assert!((bounding_radius(&parts) - 1.0).abs() < 1e-6);
}

#[test]
fn the_p38_bakes_dark_junctions_and_open_tops() {
    let asset = crate::UsdAircraftAsset::p38g().expect("p38g");
    let skin = |path: &str| {
        asset
            .parts()
            .iter()
            .find(|p| p.prim_path == path)
            .expect(path)
    };
    let wing = skin("/P38g/Wing/UpperOlive");
    // Medians: the wing skin runs on inside the gondola and booms, where it is buried.
    let median = |part: &UsdMeshPart| {
        let mut values: Vec<f32> = part.vertices.iter().map(|v| v.occlusion).collect();
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    };
    let darkest = wing
        .vertices
        .iter()
        .map(|v| v.occlusion)
        .fold(1.0, f32::min);
    assert!(median(wing) > 0.85, "upper wing median {}", median(wing));
    assert!(
        darkest < 0.7,
        "the wing roots meet the gondola and booms: {darkest}"
    );
    // The open gear bays are deep, enclosed cavities.
    for bay in [
        "/P38g/Gondola/NoseBay/BayInterior",
        "/P38g/Booms/MainBayLeft/BayInterior",
        "/P38g/Booms/MainBayRight/BayInterior",
    ] {
        let bay = skin(bay);
        assert!(
            median(bay) < 0.6,
            "{} median {}",
            bay.prim_path,
            median(bay)
        );
    }
}

#[test]
fn a_bake_is_the_same_however_many_cores_share_it() {
    let asset = crate::UsdAircraftAsset::fixed_wing_uav().expect("fixed-wing UAV");
    let table = |workers: Option<usize>| {
        let mut parts = asset.parts().to_vec();
        match workers {
            Some(workers) => bake_across(&mut parts, workers),
            None => bake(&mut parts),
        }
        baked_table(&parts)
    };
    let alone = table(Some(1));
    // Enough probes that three workers each take a share of their own.
    assert!(alone.len() > 4 * 3 * 256, "{} bytes", alone.len());
    assert!(alone.chunks(4).any(|v| v != 1.0_f32.to_le_bytes()));
    assert_eq!(table(Some(3)), alone);
    assert_eq!(table(Some(7)), alone);
    assert_eq!(table(None), alone);
}

#[test]
fn the_screen_is_absent_from_both_bakes_but_ink_and_placards_remain() {
    use crate::usd_aircraft::{PartSurface, cabin_light};

    let mut face = part_from(&[[Vec3::ZERO, Vec3::X, Vec3::Y]], Vec3::Z);
    face.role = PartRole::DisplaySurface;
    face.material.opacity = 1.;
    for path in ["/Instruments/top_left/airspeed", "/Placards/Registration"] {
        face.prim_path = path.into();
        face.surface = PartSurface::Display {
            uv_rect: [0., 0., 1., 1.],
            glow_rgb: [0.; 3],
        };
        assert!(super::occludes(&face) && super::receives(&face) && cabin_light::receives(&face));
    }
    let mut screen = face.clone();
    screen.prim_path = "/Avionics/MainDisplay/Screen".into();
    screen.surface = PartSurface::Material;
    for live in [false, true] {
        if live {
            screen.surface = PartSurface::Screen {
                uv_rect: [0., 0., 1., 1.],
            };
        }
        assert!(!super::receives(&screen) && !cabin_light::receives(&screen));
        let parts = [face.clone(), screen.clone()];
        assert_eq!(super::occluders(&parts).len(), 1);
        assert_eq!(
            baked_table_compact(&parts),
            baked_table_compact(std::slice::from_ref(&face))
        );
        assert_eq!(
            cabin_light::bake::table(&parts),
            cabin_light::bake::table(std::slice::from_ref(&face))
        );
    }
}

#[test]
fn fine_hardware_still_casts_a_shadow_without_a_light_sample() {
    use crate::usd_aircraft::cabin_light;

    let mut screw = part_from(&[[Vec3::ZERO, Vec3::X, Vec3::Y]], Vec3::Z);
    screw.role = PartRole::CabinInterior;
    screw.material.opacity = 1.;
    assert!(cabin_light::receives(&screw));
    screw.detail.omit_cabin_light = true;
    assert!(!cabin_light::receives(&screw));
    assert!(super::occludes(&screw));
}

/// Whether a lamp on a panel is lit changes from one moment to the next, so the light that is
/// baked for good knows it as a dark lens. The lights of the cabin's ceiling are baked.
#[test]
fn a_lamp_of_the_panel_lights_nothing_around_it() {
    use crate::usd_aircraft::cabin_light;

    let quad = |z: f32, normal| {
        let at = |x: f32, y: f32| Vec3::new(x, y, z);
        let [a, mut b, c, mut d] = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
        if normal == Vec3::NEG_Z {
            std::mem::swap(&mut b, &mut d);
        }
        part_from(&[[a, b, c], [a, c, d]], normal)
    };
    let mut floor = quad(0.0, Vec3::Z);
    floor.role = PartRole::CabinInterior;
    floor.material.opacity = 1.0;
    let table = |role, glow: f32| {
        let mut over = quad(0.3, Vec3::NEG_Z);
        over.role = role;
        over.material.opacity = 1.0;
        over.material.diffuse_rgb = [0.9; 3];
        over.material.emissive_rgb = [glow; 3];
        assert!(super::receives(&over) && cabin_light::receives(&over));
        cabin_light::bake::table(&[floor.clone(), over])
    };
    let dark = table(PartRole::CabinInterior, 0.0);
    assert_ne!(table(PartRole::CabinInterior, 1.0), dark);
    assert_eq!(table(PartRole::PanelLamp, 1.0), dark);
}

#[test]
fn repaint_reuses_only_coincident_receivers() -> Result<(), Box<dyn std::error::Error>> {
    let mut source = part_from(&[[Vec3::ZERO, Vec3::X, Vec3::Y]], Vec3::Z);
    for vertex in &mut source.vertices {
        vertex.occlusion = 0.25;
    }
    let donor = crate::UsdAircraftAsset::from_parts(vec![source.clone()]);
    let mut candidate = source;
    candidate.material.diffuse_rgb = [0.77; 3];
    for vertex in &mut candidate.vertices {
        vertex.occlusion = 1.;
    }
    let apply = |a: &mut UsdMeshPart| super::reuse_baked_by_path(std::slice::from_mut(a), &donor);
    let mut paint = candidate.clone();
    assert!(apply(&mut paint));
    assert!(paint.vertices.iter().all(|v| v.occlusion == 0.25));
    let mut shifted = candidate.clone();
    shifted.rest_to_aircraft = DMat4::from_translation(glam::DVec3::Y * 0.002);
    assert!(!apply(&mut shifted));
    let mut reversed = candidate.clone();
    reversed.indices.reverse();
    assert!(!apply(&mut reversed));
    let mut bent = candidate.clone();
    bent.vertices.first_mut().ok_or("no corner")?.normal = Vec3::X.to_array();
    assert!(!apply(&mut bent));
    let mut moved = candidate.clone();
    moved.vertices.first_mut().ok_or("no corner")?.position = [0., 0., 0.001];
    assert!(!apply(&mut moved));

    // One of two matches is below the reuse floor. The caller may
    // subsequently bake without any light from this donor.
    moved.prim_path.push_str("/new");
    let mut parts = [candidate, moved];
    assert!(!super::reuse_baked_by_path(&mut parts, &donor));
    assert!(
        parts
            .iter()
            .flat_map(|p| &p.vertices)
            .all(|v| v.occlusion == 1.)
    );
    Ok(())
}
