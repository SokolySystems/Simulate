//! The offline bake behind a cabin-light table.

mod panorama;

use std::collections::HashMap;
use std::io::Write;
use std::ops::{Add, Mul};
use std::sync::Mutex;

use glam::{Mat3, Vec3};

use super::{MAGIC, PLANES, WindowLight, receives};
use crate::usd_aircraft::occlusion::{
    Bvh, ORIGIN_LIFT_M, hemisphere_above, occluders, occludes, probes_of,
};
use crate::{PartRole, UsdMeshPart};

/// Rays per vertex that look for the windows and lamps.
const WINDOW_RAYS: u32 = 384;
/// Rays per vertex and bounce that gather light from the lining.
const BOUNCE_RAYS: u32 = 64;
/// Bounces followed; a dark flight deck returns under a tenth of its light after three.
const BOUNCES: usize = 3;
/// Farther than any part of an airframe from any other, metres.
const REACH_M: f32 = 200.0;
/// How far the crew turn the flight deck's flood lamps down, as a share of the cabin's
/// (assumed).
const DIMMED_FLOOD: f32 = 0.35;
/// Passes that spread each vertex's light over its neighbours on the same smooth surface,
/// and the distance that spread falls off over, metres.
const SMOOTHINGS: usize = 4;
const SMOOTHING_M: f32 = 0.12;

/// What a ray finds where it lands.
#[derive(Clone, Copy)]
struct Facet {
    diffuse: Vec3,
    cabin: bool,
    normal: Vec3,
    /// Luminance of a lamp for general lighting, not of an indicator.
    lamp: f32,
    /// Diffuse reflectance, and the receiving vertices at its corners inside the cabin.
    inside: Option<(f32, [u32; 3])>,
}

struct Scene {
    // Use a sub-millimetre launch on the close-set Skyhawk hardware.
    // The shared occlusion hemisphere otherwise starts 10 mm away.
    detailed: bool,
    bvh: Bvh,
    facets: Vec<Facet>,
    probes: Vec<(Vec3, Vec3)>,
}

/// Light found at a vertex, as shares of its cosine-weighted hemisphere.
#[derive(Clone, Copy, Default)]
struct Traced {
    /// Seen through the windows.
    open: f32,
    /// Returned by the lining under a uniform world of unit radiance.
    bounced: f32,
    /// Seen of lamps and returned by the lining, in units of a lamp's radiance.
    lamps: f32,
    lamps_bounced: f32,
    /// Summed direction of the rays that see out.
    toward: Vec3,
}

impl Add for Traced {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            open: self.open + other.open,
            bounced: self.bounced + other.bounced,
            lamps: self.lamps + other.lamps,
            lamps_bounced: self.lamps_bounced + other.lamps_bounced,
            toward: self.toward + other.toward,
        }
    }
}

impl Mul<f32> for Traced {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self {
            open: self.open * by,
            bounced: self.bounced * by,
            lamps: self.lamps * by,
            lamps_bounced: self.lamps_bounced * by,
            toward: self.toward * by,
        }
    }
}

fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl Scene {
    fn new(parts: &[UsdMeshPart]) -> Self {
        let mut facets = Vec::new();
        let mut first = 0_u32;
        for part in parts {
            if occludes(part) {
                facets.extend(part_facets(part, first));
            }
            if receives(part) {
                first += part.vertices.len() as u32;
            }
        }
        Self {
            detailed: parts.first().is_some_and(|p| p.detail.share_light_probes),
            bvh: Bvh::new(occluders(parts)),
            facets,
            probes: probes_of(parts, receives).collect(),
        }
    }

    /// Where a ray lands inside the cabin, or `None` where it leaves through a window. The
    /// outer face of the airframe seen through a window counts as outdoors.
    fn land(&self, origin: Vec3, dir: Vec3) -> Option<(Facet, bool)> {
        let (_, triangle) = self.bvh.nearest(origin, dir, REACH_M)?;
        let facet = self.facets[triangle.id as usize];
        let faces_ray = facet.normal.dot(dir) < 0.0;
        (facet.inside.is_some() || !faces_ray).then_some((facet, faces_ray))
    }

    fn rays(&self, index: usize, count: u32) -> impl Iterator<Item = (Vec3, Vec3)> {
        let (position, normal) = self.probes.get(index).copied().unwrap_or_default();
        let lift = if self.detailed {
            0.00075
        } else {
            ORIGIN_LIFT_M
        };
        hemisphere_above(position, normal, index, count, lift)
    }

    fn windows(&self, index: usize) -> Traced {
        let mut out = Traced::default();
        for (origin, dir) in self.rays(index, WINDOW_RAYS) {
            match self.land(origin, dir) {
                None => {
                    out.open += 1.0;
                    out.toward += dir;
                }
                Some((facet, true)) => out.lamps += facet.lamp,
                Some(_) => {}
            }
        }
        out * (1.0 / WINDOW_RAYS as f32)
    }

    /// Light the cabin returns to one vertex; the unlined inner face of the hull is dark.
    fn bounce(&self, index: usize, light: &[[f32; 2]]) -> [f32; 2] {
        let mut sum = [0.0; 2];
        for (origin, dir) in self.rays(index, BOUNCE_RAYS) {
            if let Some((facet, true)) = self.land(origin, dir)
                && let Some((albedo, corners)) = facet.inside
            {
                for [day, lamps] in corners.map(|i| light[i as usize]) {
                    sum[0] += albedo * day / 3.0;
                    sum[1] += albedo * lamps / 3.0;
                }
            }
        }
        sum.map(|s| s / BOUNCE_RAYS as f32)
    }
}

fn part_facets(part: &UsdMeshPart, first: u32) -> impl Iterator<Item = Facet> {
    let rest = part.rest_to_aircraft.as_mat4();
    let albedo = luminance(part.material.diffuse_rgb).clamp(0.0, 0.9);
    let glow = luminance(part.material.emissive_rgb);
    // What is baked stays, and a lamp of the panel is lit and dark as the avionics have it.
    let lasts = part.role != PartRole::PanelLamp;
    let lamp = match (
        lasts && albedo > 0.7 && glow > 0.5,
        part.prim_path.contains("/FlightDeck/"),
    ) {
        (true, false) => 1.0,
        (true, true) => DIMMED_FLOOD,
        (false, _) => 0.0,
    };
    let inside = receives(part);
    let at = move |i: u32| rest.transform_point3(Vec3::from(part.vertices[i as usize].position));
    let triangles = part.indices.as_chunks::<3>().0.iter().copied();
    triangles.map(move |[a, b, c]| Facet {
        normal: (at(b) - at(a)).cross(at(c) - at(a)),
        diffuse: Vec3::from(part.material.diffuse_rgb).clamp(Vec3::ZERO, Vec3::ONE),
        cabin: part.role.is_cabin(),
        lamp,
        inside: inside.then_some((albedo, [first + a, first + b, first + c])),
    })
}

fn across<T: Send + Default + Clone>(count: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let mut out = vec![T::default(); count];
    let share = count.div_ceil(workers * 16).max(1);
    let queue = Mutex::new(out.chunks_mut(share).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let Some((chunk, slots)) = queue.lock().unwrap().next() else {
                        break;
                    };
                    for (i, slot) in slots.iter_mut().enumerate() {
                        *slot = job(chunk * share + i);
                    }
                }
            });
        }
    });
    out
}

/// Meshes repeat a point for each face or seam that meets there. Returns one probe for each
/// place and facing, and which of those stands for every probe.
fn shared(probes: &[(Vec3, Vec3)]) -> (Vec<usize>, Vec<usize>) {
    let mut leaders = Vec::new();
    let mut seen = HashMap::new();
    let leader_of = probes
        .iter()
        .enumerate()
        .map(|(i, (position, normal))| {
            let key = (
                (*position * 4_000.0).round().as_ivec3(),
                (*normal * 60.0).round().as_ivec3(),
            );
            *seen.entry(key).or_insert_with(|| {
                leaders.push(i);
                leaders.len() - 1
            })
        })
        .collect();
    (leaders, leader_of)
}

/// Evens out the ray noise along each smooth surface; creases and far neighbours stay apart.
fn smooth(
    scene: &Scene,
    leaders: &[usize],
    leader_of: &[usize],
    mut found: Vec<Traced>,
) -> Vec<Traced> {
    let radius = if scene.detailed { 0.019 } else { SMOOTHING_M };
    let weight = |a: usize, b: usize| {
        let ((pa, na), (pb, nb)) = (scene.probes[leaders[a]], scene.probes[leaders[b]]);
        na.dot(nb).max(0.0).powi(8) * (-(pa - pb).length_squared() / radius.powi(2)).exp()
    };
    let edges: Vec<(usize, usize, f32)> = scene
        .facets
        .iter()
        .filter_map(|facet| facet.inside)
        .flat_map(|(_, [a, b, c])| [(a, b), (b, c), (c, a)])
        .map(|(a, b)| (leader_of[a as usize], leader_of[b as usize]))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (a, b, weight(a, b)))
        .collect();
    let passes = if scene.detailed { 2 } else { SMOOTHINGS };
    for _ in 0..passes {
        let mut sums: Vec<(Traced, f32)> = found.iter().map(|t| (*t, 1.0)).collect();
        for &(a, b, w) in &edges {
            sums[a] = (sums[a].0 + found[b] * w, sums[a].1 + w);
            sums[b] = (sums[b].0 + found[a] * w, sums[b].1 + w);
        }
        found = sums.into_iter().map(|(sum, w)| sum * (1.0 / w)).collect();
    }
    found
}

/// Traces the whole cabin.
fn trace(scene: &Scene, parts: &[UsdMeshPart]) -> Vec<Traced> {
    let (leaders, leader_of) = super::ProbeMap::new(parts, receives)
        .shared()
        .unwrap_or_else(|| shared(&scene.probes));
    let mut found = across(leaders.len(), |i| scene.windows(leaders[i]));
    for _ in 0..BOUNCES {
        let light: Vec<[f32; 2]> = leader_of
            .iter()
            .map(|&slot| found[slot])
            .map(|t| [t.open + t.bounced, t.lamps + t.lamps_bounced])
            .collect();
        let returned = across(leaders.len(), |i| scene.bounce(leaders[i], &light));
        for (t, [day, lamps]) in found.iter_mut().zip(returned) {
            (t.bounced, t.lamps_bounced) = (day, lamps);
        }
    }
    let found = smooth(scene, &leaders, &leader_of, found);
    leader_of.iter().map(|&slot| found[slot]).collect()
}

/// The packed window share at one vertex in `every`, beside what a fresh trace finds there
/// before smoothing.
pub(in crate::usd_aircraft) fn spot_check(parts: &[UsdMeshPart], every: usize) -> Vec<(f32, f32)> {
    let scene = Scene::new(parts);
    let packed: Vec<f32> = parts
        .iter()
        .filter(|part| receives(part))
        .flat_map(|part| &part.vertices)
        .map(|v| f32::from(v.window.0[0]) / 255.0)
        .collect();
    let picked: Vec<usize> = (0..packed.len()).step_by(every).collect();
    let fresh = across(picked.len(), |i| scene.windows(picked[i]).open);
    picked
        .iter()
        .zip(fresh)
        .map(|(&i, fresh)| (packed[i], fresh.sqrt()))
        .collect()
}

fn pack(traced: Traced, to_local: Mat3) -> WindowLight {
    let unit = |v: f32| (v.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
    let signed = |v: f32| ((v.clamp(-1.0, 1.0) * 127.0).round() as i8).to_le_bytes()[0];
    let d = (to_local * traced.toward).normalize_or_zero();
    WindowLight([
        unit(traced.open),
        unit(traced.bounced),
        unit(traced.lamps + traced.lamps_bounced),
        255,
        signed(d.x),
        signed(d.y),
        signed(d.z),
        signed(traced.toward.length() / traced.open.max(1e-6)),
    ])
}

/// The table [`super::apply`] reads.
pub(in crate::usd_aircraft) fn table(parts: &[UsdMeshPart]) -> Vec<u8> {
    let scene = Scene::new(parts);
    pack_table(parts, &trace(&scene, parts))
}

/// Gather the radiance of the interior from the same solved light field.
pub(in crate::usd_aircraft) fn tables(parts: &[UsdMeshPart]) -> (Vec<u8>, Vec<u8>) {
    let scene = Scene::new(parts);
    let traced = trace(&scene, parts);
    (pack_table(parts, &traced), panorama::bake(&scene, &traced))
}

fn pack_table(parts: &[UsdMeshPart], traced: &[Traced]) -> Vec<u8> {
    let mut rows = Vec::with_capacity(traced.len());
    let mut next = traced.iter();
    for part in parts.iter().filter(|part| receives(part)) {
        let to_local = Mat3::from_mat4(part.rest_to_aircraft.as_mat4()).transpose();
        rows.extend(
            next.by_ref()
                .take(part.vertices.len())
                .map(|t| pack(*t, to_local).to_bytes()),
        );
    }
    let map = super::ProbeMap::new(parts, receives);
    let rows: Vec<_> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(i, row)| map.first(i).then_some(row))
        .collect();
    let planes: Vec<u8> = (0..PLANES)
        .flat_map(|plane| rows.iter().map(move |row| row[plane]))
        .collect();
    let mut out = Vec::from(*MAGIC);
    out.extend_from_slice(&u32::try_from(rows.len()).unwrap().to_le_bytes());
    let mut encoder = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::best());
    encoder.write_all(&planes).unwrap();
    encoder.finish().unwrap();
    out
}
