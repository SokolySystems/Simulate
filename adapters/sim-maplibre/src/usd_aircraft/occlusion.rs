//! Per-vertex ambient occlusion baked once per airframe from its own rest-pose triangles.
//!
//! Each vertex casts a fixed cosine-weighted ray set over its hemisphere; hits closer than
//! the occlusion radius darken the vertex, nearer hits more. Only sky light (the hemisphere
//! and environment terms) is attenuated in the shaders, so the bake darkens junctions,
//! nacelle undersides and wheel wells without dimming direct sun.
//!
//! What lies beyond that radius hides sky without darkening: a wing a metre over a strut
//! stands between it and the zenith, and is itself lit from the ground. The same rays count
//! the share of the sky hidden so, which the shaders light like an underside.

use std::collections::HashMap;
use std::io::Read;

use flate2::read::ZlibDecoder;
use glam::{Mat3, Vec3};

use super::{PartRole, UsdAircraftAsset, UsdMeshPart, WindowLight};

use super::probe_map::ProbeMap;

mod bvh;

pub(super) use bvh::Bvh;
use bvh::Triangle;

/// Magic prefix of compact zlib-compressed tables: 16-bit occlusion of every vertex, then
/// 8-bit hidden sky.
const COMPACT_MAGIC: &[u8; 4] = b"AOZ3";
/// Bytes per vertex of a compact table.
const COMPACT_BYTES: usize = 3;

/// Rays per vertex: enough that the fixed pattern, rotated per vertex, reads as smooth
/// gradients across the coarse airframe tessellation.
const RAYS: u32 = 32;
/// Occlusion radius as a fraction of the airframe's bounding radius.
const RADIUS_FRACTION: f32 = 0.12;
/// Origin lift along the normal, above the thin overlay skins (access panels, decals).
pub(super) const ORIGIN_LIFT_M: f32 = 0.01;

/// What the airframe keeps from one vertex.
#[derive(Clone, Copy)]
struct Shelter {
    /// Share of the hemisphere left open nearby.
    open: f32,
    /// Share of the sky hidden from afar.
    hidden: f32,
}

/// Writes [`crate::UsdMeshVertex::occlusion`] and the hidden sky for every vertex of `parts`.
pub(super) fn bake(parts: &mut [UsdMeshPart]) {
    bake_across(parts, cores());
}

/// [`bake`] with the probes shared among `workers` threads where the target has threads.
fn bake_across(parts: &mut [UsdMeshPart], workers: usize) {
    let bvh = Bvh::new(occluders(parts));
    let reach = reach_m(parts);
    let map = ProbeMap::new(parts, receives);
    let probes: Vec<_> = probes(parts)
        .enumerate()
        .filter_map(|(i, v)| map.first(i).then_some(v))
        .collect();
    let bare = Shelter {
        open: 1.0,
        hidden: 0.0,
    };
    let mut shelters = vec![bare; probes.len()];
    sample_parallel(&bvh, &probes, &mut shelters, reach, workers);
    let mut values = (0..).map(|i| shelters.get(map.slot(i)).copied());
    for part in parts.iter_mut().filter(|part| receives(part)) {
        let outdoors = !part.role.is_cabin();
        for vertex in &mut part.vertices {
            let shelter = values.next().flatten().unwrap_or(bare);
            vertex.occlusion = shelter.open;
            if outdoors {
                vertex.window = WindowLight::hidden_sky(shelter.hidden);
            }
        }
    }
}

/// How far the airframe's own surfaces darken one another, metres.
fn reach_m(parts: &[UsdMeshPart]) -> f32 {
    (bounding_radius(parts) * RADIUS_FRACTION).clamp(0.25, 2.5)
}

/// Rest-pose position and normal of every vertex that receives occlusion.
fn probes(parts: &[UsdMeshPart]) -> impl Iterator<Item = (Vec3, Vec3)> {
    probes_of(parts, receives)
}

/// Rest-pose position and normal of every vertex of the parts `wanted` picks.
pub(super) fn probes_of(
    parts: &[UsdMeshPart],
    wanted: fn(&UsdMeshPart) -> bool,
) -> impl Iterator<Item = (Vec3, Vec3)> {
    parts
        .iter()
        .filter(move |part| wanted(part))
        .flat_map(|part| {
            let rest = part.rest_to_aircraft.as_mat4();
            let normals = Mat3::from_mat4(rest);
            part.vertices.iter().map(move |v| {
                let normal = (normals * Vec3::from_array(v.normal)).normalize_or(Vec3::Z);
                (rest.transform_point3(Vec3::from_array(v.position)), normal)
            })
        })
}

/// Occlusion `parts` carry and what a bake gives, at one vertex in `every`.
#[cfg(test)]
pub(super) fn spot_check(parts: &[UsdMeshPart], every: usize) -> Vec<(f32, f32)> {
    let bvh = Bvh::new(occluders(parts));
    let reach = reach_m(parts);
    let carried = parts
        .iter()
        .filter(|part| receives(part))
        .flat_map(|part| part.vertices.iter().map(|v| v.occlusion));
    probes(parts)
        .zip(carried)
        .enumerate()
        .step_by(every)
        .map(|(seed, ((position, normal), carried))| {
            (carried, shelter(&bvh, position, normal, reach, seed).open)
        })
        .collect()
}

/// Writes the occlusion of a table baked ahead of time, supporting both the compact
/// `AOZ3` format (4-byte magic, `u32` vertex count LE, zlib-compressed values) and legacy raw
/// little-endian `f32` tables, which know no hidden sky. Returns `false`, leaving `parts` untouched,
/// when the table is corrupt or not this airframe's size.
pub(super) fn apply_baked(parts: &mut [UsdMeshPart], table: &[u8]) -> bool {
    let receiving: usize = parts
        .iter()
        .filter(|part| receives(part))
        .map(|part| part.vertices.len())
        .sum();
    if let Some(payload) = table.strip_prefix(COMPACT_MAGIC) {
        return apply_compact(parts, payload);
    }
    let (values, rest) = table.as_chunks::<4>();
    if !rest.is_empty() || values.len() != receiving {
        return false;
    }
    let mut values = values.iter();
    for part in parts.iter_mut().filter(|part| receives(part)) {
        for (vertex, value) in part.vertices.iter_mut().zip(values.by_ref()) {
            vertex.occlusion = f32::from_le_bytes(*value);
        }
    }
    true
}

fn apply_compact(parts: &mut [UsdMeshPart], payload: &[u8]) -> bool {
    let map = ProbeMap::new(parts, receives);
    let receiving = map.len();
    let Some((count_bytes, compressed)) = payload.split_first_chunk::<4>() else {
        return false;
    };
    let count = u32::from_le_bytes(*count_bytes) as usize;
    if count != receiving {
        return false;
    }
    let expected_bytes = count.saturating_mul(COMPACT_BYTES);
    let mut raw = Vec::with_capacity(expected_bytes);
    let mut decoder = ZlibDecoder::new(compressed);
    if decoder.read_to_end(&mut raw).is_err() || raw.len() != expected_bytes {
        return false;
    }
    let Some((open, hidden)) = raw.split_at_checked(count.saturating_mul(2)) else {
        return false;
    };
    let open = open.as_chunks::<2>().0;
    let mut values = (0..)
        .map(|i| map.slot(i))
        .map_while(|slot| open.get(slot).zip(hidden.get(slot)));
    for part in parts.iter_mut().filter(|part| receives(part)) {
        let outdoors = !part.role.is_cabin();
        for (vertex, (open, hidden)) in part.vertices.iter_mut().zip(values.by_ref()) {
            vertex.occlusion = f32::from(u16::from_le_bytes(*open)) / 65_535.0;
            if outdoors {
                vertex.window = WindowLight::from_hidden_byte(*hidden);
            }
        }
    }
    true
}

/// Require the same installed triangles and receiver order. Paint and
/// texture coordinates may change independently of occlusion.
pub(super) fn same_surface(a: &UsdMeshPart, b: &UsdMeshPart) -> bool {
    a.role == b.role
        && a.rest_to_aircraft == b.rest_to_aircraft
        && a.detail.omit_cabin_light == b.detail.omit_cabin_light
        && a.vertices.len() == b.vertices.len()
        && a.indices == b.indices
        && a.vertices
            .iter()
            .zip(&b.vertices)
            .all(|(p, q)| p.position == q.position && p.normal == q.normal)
}

/// Transfer lighting by path for repaints. Check the 80% coverage floor
/// before any write, so a failed attempt cannot leave window light on a
/// subset of the parts when the caller bakes the airframe again.
pub(super) fn reuse_baked_by_path(dst: &mut [UsdMeshPart], donor: &UsdAircraftAsset) -> bool {
    let by_path: HashMap<_, _> = donor
        .parts()
        .iter()
        .filter(|part| receives(part))
        .map(|part| (part.prim_path.as_str(), part))
        .collect();
    let (mut matched, mut total) = (0_usize, 0_usize);
    let mut transfers = Vec::new();
    for part in dst.iter_mut().filter(|part| receives(part)) {
        total = total.saturating_add(part.vertices.len());
        let Some(&src) = by_path.get(part.prim_path.as_str()) else {
            continue;
        };
        if same_surface(src, part) {
            matched = matched.saturating_add(part.vertices.len());
            transfers.push((part, src));
        }
    }
    if total == 0 || matched.saturating_mul(5) < total.saturating_mul(4) {
        return false;
    }
    for (dst_part, src_part) in transfers {
        for (dst_v, src_v) in dst_part.vertices.iter_mut().zip(&src_part.vertices) {
            dst_v.occlusion = src_v.occlusion;
            dst_v.window = src_v.window;
        }
    }
    true
}

/// The table [`apply_baked`] reads, from `parts` whose occlusion is already baked.
#[cfg(test)]
pub(super) fn baked_table(parts: &[UsdMeshPart]) -> Vec<u8> {
    parts
        .iter()
        .filter(|part| receives(part))
        .flat_map(|part| &part.vertices)
        .flat_map(|vertex| vertex.occlusion.to_le_bytes())
        .collect()
}

/// Count actual ambient samples, including the positions lit through windows.
#[cfg(test)]
pub(super) fn sample_count(parts: &[UsdMeshPart]) -> usize {
    ProbeMap::new(parts, receives).len()
}

/// Compact `AOZ3` table for [`apply_baked`].
#[cfg(test)]
pub(super) fn baked_table_compact(parts: &[UsdMeshPart]) -> Vec<u8> {
    use std::io::Write;
    let (mut raw, mut hidden) = (Vec::new(), Vec::new());
    let mut count = 0_u32;
    let map = ProbeMap::new(parts, receives);
    let mut indices = 0..;
    for part in parts.iter().filter(|part| receives(part)) {
        for (vertex, index) in part.vertices.iter().zip(indices.by_ref()) {
            if !map.first(index) {
                continue;
            }
            let q = (vertex.occlusion.clamp(0.0, 1.0) * 65_535.0).round() as u16;
            raw.extend_from_slice(&q.to_le_bytes());
            hidden.push(if part.role.is_cabin() {
                0
            } else {
                vertex.window.to_bytes()[0]
            });
            count = count.wrapping_add(1);
        }
    }
    raw.append(&mut hidden);
    let mut out = Vec::from(*COMPACT_MAGIC);
    out.extend_from_slice(&count.to_le_bytes());
    let mut encoder = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::best());
    encoder.write_all(&raw).ok();
    encoder.finish().ok();
    out
}

/// Largest distance of any rest-pose vertex from the aircraft origin.
pub(super) fn bounding_radius(parts: &[UsdMeshPart]) -> f32 {
    parts
        .iter()
        .flat_map(|part| {
            let rest = part.rest_to_aircraft.as_mat4();
            part.vertices
                .iter()
                .map(move |v| rest.transform_point3(Vec3::from_array(v.position)).length())
        })
        .fold(0.0, f32::max)
}

/// Lowest rest-pose height on the aircraft `+Z` axis, ignoring the propeller blur disc.
pub(super) fn lowest_point_z(parts: &[UsdMeshPart]) -> f32 {
    let lowest = parts
        .iter()
        .filter(|part| receives(part))
        .flat_map(|part| {
            let rest = part.rest_to_aircraft.as_mat4();
            part.vertices
                .iter()
                .map(move |v| rest.transform_point3(Vec3::from_array(v.position)).z)
        })
        .fold(f32::INFINITY, f32::min);
    if lowest.is_finite() { lowest } else { 0.0 }
}

/// A replaceable image owns its illumination even while it is switched off.
/// Printed faces and labels share the display role and still need the bake.
pub(super) fn image_screen(part: &UsdMeshPart) -> bool {
    part.role == PartRole::DisplaySurface && part.prim_path.ends_with("/Screen")
}

/// Opaque, static-looking skins occlude; glass, spinning blades, the blur disc and the
/// cockpit's moving controls (whose shadow would stay behind at their rest pose) do not.
pub(super) fn occludes(part: &UsdMeshPart) -> bool {
    !image_screen(part)
        && part.material.opacity >= 0.999
        && !matches!(
            part.role,
            PartRole::CabinGlass
                | PartRole::PropellerBlades
                | PartRole::PropellerDisc
                | PartRole::CockpitControl
        )
}

fn receives(part: &UsdMeshPart) -> bool {
    part.role != PartRole::PropellerDisc && !part.detail.omit_occlusion && !image_screen(part)
}

pub(super) fn occluders(parts: &[UsdMeshPart]) -> Vec<Triangle> {
    let mut triangles = Vec::new();
    for part in parts.iter().filter(|part| occludes(part)) {
        let rest = part.rest_to_aircraft.as_mat4();
        let corner = |index: &u32| {
            part.vertices
                .get(*index as usize)
                .map(|v| rest.transform_point3(Vec3::from_array(v.position)))
        };
        for [a, b, c] in part.indices.as_chunks::<3>().0 {
            if let (Some(a), Some(b), Some(c)) = (corner(a), corner(b), corner(c)) {
                let id = u32::try_from(triangles.len()).unwrap_or(u32::MAX);
                triangles.push(Triangle { a, b, c, id });
            }
        }
    }
    triangles
}

/// The machine's cores.
#[cfg(not(target_arch = "wasm32"))]
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// Browsers give this crate no threads.
#[cfg(target_arch = "wasm32")]
fn cores() -> usize {
    1
}

/// Splits the probes across `workers` threads.
#[cfg(not(target_arch = "wasm32"))]
fn sample_parallel(
    bvh: &Bvh,
    probes: &[(Vec3, Vec3)],
    shelters: &mut [Shelter],
    reach: f32,
    workers: usize,
) {
    let chunk = probes.len().div_ceil(workers.max(1)).max(256);
    std::thread::scope(|scope| {
        let shares = probes.chunks(chunk).zip(shelters.chunks_mut(chunk));
        for (share, (inputs, outputs)) in shares.enumerate() {
            let first = share * chunk;
            let spawned = std::thread::Builder::new()
                .name("usd-ao-bake".to_owned())
                .spawn_scoped(scope, move || {
                    sample_all(bvh, inputs, outputs, reach, first)
                });
            if let Err(error) = spawned {
                tracing::warn!(%error, "ambient occlusion worker failed to start; chunk left open");
            }
        }
    });
}

/// Without threads the bake runs on the caller, whatever `_workers` asks for.
#[cfg(target_arch = "wasm32")]
fn sample_parallel(
    bvh: &Bvh,
    probes: &[(Vec3, Vec3)],
    shelters: &mut [Shelter],
    reach: f32,
    _workers: usize,
) {
    sample_all(bvh, probes, shelters, reach, 0);
}

/// Samples a share of the airframe's probes that starts at probe `first`. A probe's ray
/// pattern is seeded by its place in the airframe, not in the share, so a bake is the
/// same on any number of cores and matches a table baked elsewhere.
fn sample_all(
    bvh: &Bvh,
    probes: &[(Vec3, Vec3)],
    shelters: &mut [Shelter],
    reach: f32,
    first: usize,
) {
    for (index, ((position, normal), out)) in probes.iter().zip(shelters.iter_mut()).enumerate() {
        *out = shelter(bvh, *position, *normal, reach, first + index);
    }
}

/// What the airframe keeps from a point: of its cosine-weighted hemisphere within `reach`,
/// nearer surfaces more, and of the sky above it what remains to surfaces farther off.
fn shelter(bvh: &Bvh, position: Vec3, normal: Vec3, reach: f32, seed: usize) -> Shelter {
    let (mut blocked, mut sky, mut hidden) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (origin, dir) in hemisphere(position, normal, seed, RAYS) {
        let hit = bvh.nearest_hit(origin, dir, f32::MAX);
        let near = hit.map_or(0.0, |t| (1.0 - t / reach).max(0.0));
        blocked += near;
        if dir.z > 0.0 {
            sky += 1.0;
            hidden += hit.map_or(0.0, |_| 1.0 - near);
        }
    }
    Shelter {
        open: (1.0 - blocked / RAYS as f32).clamp(0.0, 1.0),
        hidden: hidden / sky.max(1.0),
    }
}

/// `rays` cosine-weighted rays over the hemisphere about `normal`, as origin and direction.
pub(super) fn hemisphere(
    position: Vec3,
    normal: Vec3,
    seed: usize,
    rays: u32,
) -> impl Iterator<Item = (Vec3, Vec3)> {
    hemisphere_above(position, normal, seed, rays, ORIGIN_LIFT_M)
}

/// Use a shorter lift only when searching for lighting between close-set parts.
pub(super) fn hemisphere_above(
    position: Vec3,
    normal: Vec3,
    seed: usize,
    rays: u32,
    lift: f32,
) -> impl Iterator<Item = (Vec3, Vec3)> {
    let (tangent, bitangent) = normal.any_orthonormal_pair();
    let origin = position + normal * lift;
    // A per-vertex rotation of the shared pattern turns banding into fine noise that the
    // vertex interpolation averages out.
    let spin = hash_unit(seed) * std::f32::consts::TAU;
    (0..rays).map(move |i| {
        let u = (i as f32 + 0.5) / rays as f32;
        let phi = radical_inverse(i) * std::f32::consts::TAU + spin;
        let r = u.sqrt();
        let local = Vec3::new(r * phi.cos(), r * phi.sin(), (1.0 - u).max(0.0).sqrt());
        let dir = tangent * local.x + bitangent * local.y + normal * local.z;
        (origin, dir.normalize_or(normal))
    })
}

/// Van der Corput radical inverse in base 2, the second Hammersley coordinate.
fn radical_inverse(i: u32) -> f32 {
    i.reverse_bits() as f32 * (1.0 / 4_294_967_296.0)
}

fn hash_unit(seed: usize) -> f32 {
    let mut x = (seed as u32).wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    (x >> 8) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests;
