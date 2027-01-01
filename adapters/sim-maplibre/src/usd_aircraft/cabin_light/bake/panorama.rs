//! Filter a directional light field for reflections on the installed
//! controls. The atlas stores light returned from opaque interior surfaces
//! separately from rays leaving the cabin. The latter see the live sky.

use super::{REACH_M, Scene, Traced, across};
use crate::usd_aircraft::gloss::{HEIGHT, PROBES, TILE, WIDTH};
use glam::{Vec2, Vec2Swizzles, Vec3, Vec4};

const SAMPLES: u32 = 128;
const EDGE: usize = 2 * TILE;

fn fold(p: Vec2) -> Vec2 {
    (Vec2::ONE - p.yx().abs()) * p.signum()
}

fn direction(x: usize, y: usize, last: usize) -> Vec3 {
    let uv = Vec2::new(x as f32, y as f32) * (2. / last as f32) - Vec2::ONE;
    let z = 1. - uv.abs().element_sum();
    let p = if z < 0. { fold(uv) } else { uv };
    p.extend(z).normalize()
}

fn lookup(dir: Vec3) -> usize {
    let p = dir.truncate() / dir.abs().element_sum();
    let uv = if dir.z < 0. { fold(p) } else { p };
    let pixel = ((uv + Vec2::ONE) * (0.5 * (EDGE - 1) as f32))
        .round()
        .as_uvec2();
    pixel.y as usize * EDGE + pixel.x as usize
}

fn incident(scene: &Scene, light: &[Traced], p: Vec3, dir: Vec3) -> Vec4 {
    let exterior = Vec4::W;
    let Some((_, triangle)) = scene.bvh.nearest(p, dir, REACH_M) else {
        return exterior;
    };
    let Some(face) = scene.facets.get(triangle.id as usize) else {
        return Vec4::ZERO;
    };
    if !face.cabin {
        // A glimpse of the canopy, wing or ground uses the exterior
        // response. A ray reaching the back of a sheet stays indoors.
        return if face.normal.dot(dir) < 0. {
            exterior
        } else {
            Vec4::ZERO
        };
    }
    let mut share = 0.008;
    if let Some((_, corners)) = face.inside {
        for corner in corners {
            if let Some(t) = light.get(corner as usize) {
                share += (t.open + t.bounced) / 3.;
            }
        }
    }
    (face.diffuse * share).extend(0.)
}

// Importance sample the half-vector distribution at normal incidence.
// The runtime multiplies by the material Fresnel and the adapted sky.
fn filtered(field: &[Vec4], n: Vec3, roughness: f32) -> Vec4 {
    let (x, y) = n.any_orthonormal_pair();
    let a2 = roughness.powi(4);
    let mut total = Vec4::ZERO;
    let mut weight = 0.;
    for sample in 0..SAMPLES {
        let u = (sample as f32 + 0.5) / SAMPLES as f32;
        let phi = (sample.reverse_bits() as f32 * (1. / 4294967296.)) * std::f32::consts::TAU;
        let z2 = (1. - u) / (1. + (a2 - 1.) * u);
        let mu = 2. * z2 - 1.;
        if mu <= 0. {
            continue;
        }
        let radial = (1. - mu * mu).max(0.).sqrt();
        let (s, c) = phi.sin_cos();
        let dir = n * mu + radial * (c * x + s * y);
        if let Some(value) = field.get(lookup(dir)) {
            total += *value * mu;
            weight += mu;
        }
    }
    total / weight.max(1.)
}

pub(super) fn bake(scene: &Scene, light: &[Traced]) -> Vec<u8> {
    let mut out = vec![0; WIDTH * HEIGHT * 4];
    for (i, pos) in PROBES.into_iter().enumerate() {
        let hits = across(EDGE * EDGE, |j| {
            incident(scene, light, pos, direction(j % EDGE, j / EDGE, EDGE - 1))
        });
        let rows = across(HEIGHT * TILE, |j| {
            let n = direction(j % TILE, (j / TILE) % TILE, TILE - 1);
            let roughness = 0.10 + (j / (TILE * TILE)) as f32 * 0.12;
            let color = filtered(&hits, n, roughness);
            color
                .to_array()
                .map(|v| (v.clamp(0., 1.).sqrt() * 255.).round() as u8)
        });
        let open = hits.iter().filter(|c| c.w > 0.5).count();
        assert!(
            open > 0 && open < hits.len(),
            "probe {i} at {pos:?} must see sky and cabin"
        );
        let lines = out.as_chunks_mut::<{ 4 * WIDTH }>().0;
        for (line, values) in lines.iter_mut().zip(rows.as_chunks::<TILE>().0) {
            let dest = line.as_chunks_mut::<{ 4 * TILE }>().0.get_mut(i);
            if let Some(tile) = dest {
                tile.copy_from_slice(values.as_flattened());
            }
        }
    }
    out
}

#[test]
fn directions_round_trip_across_the_fold() {
    for y in 0..EDGE {
        for x in 0..EDGE {
            let n = direction(x, y, EDGE - 1);
            let i = lookup(n);
            assert!(i < EDGE * EDGE);
            let back = direction(i % EDGE, i / EDGE, EDGE - 1);
            assert!((n - back).length() < 0.0001);
        }
    }
}
