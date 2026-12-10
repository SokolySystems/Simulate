//! OGC 3D Tiles JSON schema and ECEF bounding-volume geometry helpers.

use glam::{DMat4, DVec3};
use serde::Deserialize;
use sim_geo::{Geodetic, geodetic_to_ecef};

/// Oriented bounding volume in WGS84 ECEF (`box` carries exact local half-axes; `sphere`/`region` fall back to bounding sphere).
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoundingObb {
    pub(crate) center_ecef: DVec3,
    pub(crate) half_axes: Option<[DVec3; 3]>,
    pub(crate) radius_m: f64,
}

impl BoundingObb {
    /// Creates a spherical bounding volume for synthetic/test nodes without OBB axes.
    #[cfg(test)]
    pub(crate) const fn sphere(center_ecef: DVec3, radius_m: f64) -> Self {
        Self {
            center_ecef,
            half_axes: None,
            radius_m,
        }
    }

    /// Exact Euclidean distance in metres from `point_ecef` to the oriented box (0 inside).
    pub(crate) fn distance_to_point(&self, point_ecef: DVec3) -> f64 {
        let Some([hx, hy, hz]) = self.half_axes else {
            return (self.center_ecef.distance(point_ecef) - self.radius_m).max(0.0);
        };
        let delta = point_ecef - self.center_ecef;
        let mut excess_sq = 0.0;
        for ax in [hx, hy, hz] {
            let len = ax.length();
            if len > 1e-9 {
                let proj = delta.dot(ax) / len;
                let ex = (proj.abs() - len).max(0.0);
                excess_sq += ex * ex;
            }
        }
        excess_sq.sqrt()
    }
}

/// Root or external OGC 3D Tiles `tileset.json` document.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TilesetFile {
    #[serde(default)]
    pub(crate) asset: Option<TilesetAsset>,
    pub(crate) root: TileNode,
}

/// Tileset-level metadata (`asset`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TilesetAsset {
    #[serde(default)]
    pub(crate) copyright: Option<String>,
}

/// One node in an OGC 3D Tiles hierarchy.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TileNode {
    pub(crate) bounding_volume: BoundingVolume,
    #[serde(default)]
    pub(crate) geometric_error: f64,
    #[serde(default)]
    pub(crate) refine: Option<Refine>,
    #[serde(default)]
    pub(crate) transform: Option<[f64; 16]>,
    #[serde(default)]
    pub(crate) content: Option<TileContent>,
    #[serde(default)]
    pub(crate) children: Vec<TileNode>,
}

/// Refinement strategy for a tile node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Refine {
    Add,
    #[default]
    Replace,
}

/// Reference to a tile payload (`.glb` or external child `.json`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TileContent {
    #[serde(default)]
    pub(crate) uri: Option<String>,
    #[serde(default)]
    pub(crate) url: Option<String>,
}

impl TileContent {
    pub(crate) fn resolved_uri(&self) -> Option<&str> {
        self.uri.as_deref().or(self.url.as_deref())
    }
}

/// OGC 3D Tiles bounding volume (`box`, `sphere`, or `region`).
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct BoundingVolume {
    #[serde(rename = "box", default)]
    pub(crate) box_obb: Option<[f64; 12]>,
    #[serde(default)]
    pub(crate) sphere: Option<[f64; 4]>,
    #[serde(default)]
    pub(crate) region: Option<[f64; 6]>,
}

impl BoundingVolume {
    /// Computes the oriented bounding box (and conservative circumradius) in WGS84 ECEF.
    pub(crate) fn bounding_obb_ecef(&self, world_from_local: DMat4) -> Option<BoundingObb> {
        if let Some([cx, cy, cz, x0, x1, x2, y0, y1, y2, z0, z1, z2]) = self.box_obb {
            let center_ecef = world_from_local.transform_point3(DVec3::new(cx, cy, cz));
            let hx = world_from_local.transform_vector3(DVec3::new(x0, x1, x2));
            let hy = world_from_local.transform_vector3(DVec3::new(y0, y1, y2));
            let hz = world_from_local.transform_vector3(DVec3::new(z0, z1, z2));
            let radius_m = (hx.length_squared() + hy.length_squared() + hz.length_squared())
                .sqrt()
                .max(1.0);
            return Some(BoundingObb {
                center_ecef,
                half_axes: Some([hx, hy, hz]),
                radius_m,
            });
        }
        if let Some([cx, cy, cz, r]) = self.sphere {
            let center_ecef = world_from_local.transform_point3(DVec3::new(cx, cy, cz));
            let scale = max_axis_scale(world_from_local);
            return Some(BoundingObb {
                center_ecef,
                half_axes: None,
                radius_m: (r * scale).max(1.0),
            });
        }
        if let Some([west, south, east, north, min_h, max_h]) = self.region {
            let center_ecef = geodetic_to_ecef(&Geodetic {
                lat_rad: 0.5 * (south + north),
                lon_rad: 0.5 * (west + east),
                height_m: 0.5 * (min_h + max_h),
            });
            let corner = geodetic_to_ecef(&Geodetic {
                lat_rad: north,
                lon_rad: east,
                height_m: max_h,
            });
            return Some(BoundingObb {
                center_ecef,
                half_axes: None,
                radius_m: center_ecef.distance(corner).max(1.0),
            });
        }
        None
    }

    /// Computes `(center_ecef_m, radius_m)` after applying `world_from_local`.
    #[cfg(test)]
    pub(crate) fn bounding_sphere_ecef(&self, world_from_local: DMat4) -> Option<(DVec3, f64)> {
        self.bounding_obb_ecef(world_from_local)
            .map(|obb| (obb.center_ecef, obb.radius_m))
    }
}

fn max_axis_scale(m: DMat4) -> f64 {
    let sx = m.x_axis.truncate().length();
    let sy = m.y_axis.truncate().length();
    let sz = m.z_axis.truncate().length();
    sx.max(sy).max(sz)
}

/// Converts a column-major `[f64; 16]` OGC tile transform to a `DMat4`.
pub(crate) fn mat4_from_tile_transform(raw: Option<[f64; 16]>) -> DMat4 {
    match raw {
        Some(cols) => DMat4::from_cols_array(&cols),
        None => DMat4::IDENTITY,
    }
}
