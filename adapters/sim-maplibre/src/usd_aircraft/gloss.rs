//! Directional reflections from the actual Skyhawk cabin. A column is a
//! fixed sampling point in metres in aircraft coordinates. Rows increase
//! in GGX roughness. Each tile covers a sphere with octahedral projection.

use glam::Vec3;

const fn probe_mm(x: i16, y: i16, z: i16) -> Vec3 {
    Vec3::new(x as f32 / 1000.0, y as f32 / 1000.0, z as f32 / 1000.0)
}

pub(crate) const PROBES: [Vec3; 8] = [
    probe_mm(-318, 566, 111),
    probe_mm(-40, 497, 98),
    probe_mm(192, 566, 97),
    probe_mm(352, 555, 115),
    probe_mm(-300, 502, 288),
    probe_mm(188, 509, 292),
    probe_mm(-3, 378, -78),
    probe_mm(-2, 238, -235),
];

pub(crate) const TILE: usize = 64;
pub(crate) const WIDTH: usize = TILE * PROBES.len();
pub(crate) const HEIGHT: usize = TILE * 4;
pub(crate) type Atlas = [u8; WIDTH * HEIGHT * 4];

/// Cache the probe on the part in its rest position. A switch must keep
/// its environment as it moves between detents.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    data: Storage,
    columns: std::sync::Arc<[Option<u8>]>,
}

#[derive(Clone, Debug)]
enum Storage {
    Embedded(&'static Atlas),
    #[cfg(feature = "survey-light")]
    Survey(std::sync::Arc<Atlas>),
}

fn column(part: &super::UsdMeshPart) -> Option<u8> {
    if !part.role.is_cabin()
        || !matches!(part.surface, super::PartSurface::Material)
        || (part.material.metallic < 0.16 && part.material.roughness > 0.39)
    {
        return None;
    }
    let mut centre = Vec3::ZERO;
    for v in &part.vertices {
        centre += Vec3::from(v.position);
    }
    let local = centre / part.vertices.len().max(1) as f32;
    let point = part.rest_to_aircraft.as_mat4().transform_point3(local);
    let (i, _) = PROBES.iter().enumerate().min_by(|(_, a), (_, b)| {
        a.distance_squared(point)
            .total_cmp(&b.distance_squared(point))
    })?;
    u8::try_from(i).ok()
}

impl Field {
    pub(crate) fn new(atlas: &'static Atlas, parts: &[super::UsdMeshPart]) -> Self {
        let columns = parts.iter().map(column).collect();
        Self {
            data: Storage::Embedded(atlas),
            columns,
        }
    }

    /// Reuse the reflection field only on a matching cabin. A livery
    /// can add exterior draws, so rebuild the draw-to-probe lookup.
    pub(super) fn repaint(
        donor: &super::UsdAircraftAsset,
        parts: &[super::UsdMeshPart],
    ) -> Option<Self> {
        let field = donor.gloss.as_ref()?;
        let interior = |p: &&super::UsdMeshPart| p.role.is_cabin();
        let mut prior = donor.parts().iter().filter(interior);
        for part in parts.iter().filter(interior) {
            let old = prior.next()?;
            if part.prim_path != old.prim_path
                || part.material != old.material
                || !super::occlusion::same_surface(part, old)
            {
                return None;
            }
        }
        prior.next().is_none().then(|| Self {
            data: field.data.clone(),
            columns: parts.iter().map(column).collect(),
        })
    }

    pub(crate) fn atlas(&self) -> &Atlas {
        match &self.data {
            Storage::Embedded(atlas) => atlas,
            #[cfg(feature = "survey-light")]
            Storage::Survey(atlas) => atlas,
        }
    }

    #[cfg(feature = "survey-light")]
    pub(super) fn surveyed(bytes: &[u8], parts: &[super::UsdMeshPart]) -> Option<Self> {
        let data = Storage::Survey(std::sync::Arc::<[u8]>::from(bytes).try_into().ok()?);
        Some(Self {
            data,
            columns: parts.iter().map(column).collect(),
        })
    }

    pub(crate) fn for_part(&self, index: usize) -> Option<u8> {
        self.columns.get(index).copied().flatten()
    }
}
