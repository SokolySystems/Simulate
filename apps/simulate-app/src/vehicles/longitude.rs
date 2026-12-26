//! The Citation Longitude: its drawn model, composed once from its package, and where it
//! starts and sits.

use std::sync::{Arc, OnceLock};

use glam::DVec3;
use sim_maplibre::{OwnshipVisualKind, UsdAircraftAsset};
use sim_pack::{VariantDescriptor, builtin_longitude_package};

use crate::error::AppSimError;

/// The slot the Longitude is drawn under. Imported aircraft take slots from zero up.
pub const LONGITUDE_VISUAL: OwnshipVisualKind = OwnshipVisualKind::External(u16::MAX);
/// Speed of a start in flight, m/s: 253 kt, under the 250 KCAS flown below 10,000 ft
/// at the start's height.
pub const SPAWN_SPEED_M_S: f64 = 125.0;
/// Static height of the flight model's reference point (its loaded centre of gravity,
/// 15.5 in below the cabin centreline) over the ground line 91.7 in below it, metres.
pub const GEAR_HEIGHT_M: f64 = 1.936;
/// The captain's eye in body axes, metres forward, right and down of the model origin.
const EYE_FRD_M: DVec3 = DVec3::new(7.187, -0.52, -0.61);

/// The captain's eye.
#[must_use]
pub const fn eye_frd_m() -> DVec3 {
    EYE_FRD_M
}

/// The drawn model in the package's default livery, composed on first use.
pub fn longitude_shared() -> Result<Arc<UsdAircraftAsset>, AppSimError> {
    static SHARED: OnceLock<Arc<UsdAircraftAsset>> = OnceLock::new();
    if let Some(asset) = SHARED.get() {
        return Ok(Arc::clone(asset));
    }
    let variant = VariantDescriptor::from_package(builtin_longitude_package()?, false);
    let livery = variant.default_livery_id().unwrap_or_default().to_owned();
    let asset = Arc::new(UsdAircraftAsset::from_variant_livery(&variant, &livery)?);
    Ok(Arc::clone(SHARED.get_or_init(|| asset)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sim_maplibre::PartSurface;

    use super::*;
    use crate::map_rig::glass_of;

    /// Every screen in the package's notes is one the host draws, and shows square pixels.
    #[test]
    fn eleven_screens_wait_for_an_avionics_host() {
        let notes = include_str!("../../../../vehicles/longitude/design/visual.md");
        let asset = longitude_shared().unwrap();
        let mut faces: BTreeMap<&str, usize> = BTreeMap::new();
        for part in asset.parts() {
            let Some(name) = part
                .prim_path
                .strip_prefix("/Longitude/Cockpit/Displays/")
                .and_then(|rest| rest.strip_suffix("/print"))
            else {
                continue;
            };
            let PartSurface::Screen { uv_rect } = part.surface else {
                panic!("{name} is not a live screen");
            };
            let [a, b, c] = [0, 1, 2].map(|i| part.vertices[i]);
            let side = |p: [f32; 3], q: [f32; 3]| glam::Vec3::from(p).distance(q.into());
            let across = (b.uv[0] - a.uv[0]).abs().max((c.uv[0] - b.uv[0]).abs());
            let down = (b.uv[1] - a.uv[1]).abs().max((c.uv[1] - b.uv[1]).abs());
            let [wide, high] = if a.uv[0] == b.uv[0] {
                [side(b.position, c.position), side(a.position, b.position)]
            } else {
                [side(a.position, b.position), side(b.position, c.position)]
            };
            let shape = (wide / across) / (high / down);
            assert!((shape - 1.0).abs() < 0.01, "{name} stretches by {shape}");
            assert!(uv_rect[2] > 0.0 && uv_rect[3] > 0.0);
            let screen = name.rsplitn(3, '_').last().unwrap();
            let count = faces.entry(screen).or_default();
            *count = count.wrapping_add(1);
        }
        assert_eq!(faces.len(), 11, "{faces:?}");
        for (screen, [wide, high]) in asset.live_screens() {
            let row = notes.lines().find(|l| l.contains(&format!("`{screen}`")));
            let size = format!("| {wide} × {high} |");
            assert!(
                row.unwrap().ends_with(&size),
                "{screen} is not noted at {size}"
            );
            assert!(faces.contains_key(screen));
            let glass = glass_of(&asset, screen).unwrap();
            let [origin, right, down] = [glass.top_left, glass.top_right, glass.bottom_left];
            assert!(right.x > origin.x, "{screen} is mirrored");
            let shape = right.distance(origin) / down.distance(origin);
            let pixels = f64::from(wide) / f64::from(high);
            assert!((shape / pixels - 1.0).abs() < 0.01, "{screen}: {shape}");
            for corner in [origin, right, down, right + down - origin] {
                let mut faces = asset.live_screen_corners(screen);
                assert!(faces.any(|at| at.distance(corner) < 1e-4), "{screen}");
            }
        }
        assert_eq!(faces["pfd_left"], 2);
        assert_eq!(faces["controller_pedestal_left"], 1);
    }
}
