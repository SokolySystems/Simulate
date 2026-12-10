//! Frustum culling (6-plane ECEF OBB), screen-space-error (SSE) refinement, and lookahead.

use glam::{DMat3, DMat4, DVec3, DVec4};
use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};

use crate::{ConformalFrameStamp, clip_from_anchor_enu};

use super::tileset::{BoundingObb, Refine};

const MAX_3DTILES_FAR_M: f64 = 25_000.0;
const ATOMIC_REPLACE_MAX_ERROR_M: f64 = 80.0;

/// Abstraction over tile nodes so traversal borrows manager storage with zero cloning.
pub(crate) trait TileTreeNode {
    fn obb(&self) -> &BoundingObb;
    fn geometric_error(&self) -> f64;
    fn refine(&self) -> Refine;
    fn has_content(&self) -> bool;
    fn content_ready(&self) -> bool;
    fn children(&self) -> &[usize];
    fn water_pruned(&self) -> bool {
        false
    }
}

/// Minimal tile node snapshot read during unit tests.
#[cfg(test)]
pub(crate) struct TraversalNode<'a> {
    pub(crate) obb: BoundingObb,
    pub(crate) geometric_error: f64,
    pub(crate) refine: Refine,
    pub(crate) has_content: bool,
    pub(crate) content_ready: bool,
    pub(crate) children: &'a [usize],
}

#[cfg(test)]
impl TileTreeNode for TraversalNode<'_> {
    fn obb(&self) -> &BoundingObb {
        &self.obb
    }

    fn geometric_error(&self) -> f64 {
        self.geometric_error
    }

    fn refine(&self) -> Refine {
        self.refine
    }

    fn has_content(&self) -> bool {
        self.has_content
    }

    fn content_ready(&self) -> bool {
        self.content_ready
    }

    fn children(&self) -> &[usize] {
        self.children
    }
}

/// Action requested for one tile index during a single frame traversal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TraversalPick {
    Draw(usize),
    Fetch { idx: usize, sse_px: f64 },
}

/// Camera and 6 normalized ECEF frustum planes derived once per frame from [`ConformalFrameStamp`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct TraversalCamera {
    eye_ecef: DVec3,
    forward_ecef: DVec3,
    sse_denom: f64,
    far_m: f64,
    planes_ecef: [DVec4; 6],
}

impl TraversalCamera {
    /// Builds a traversal camera and normalized WebGPU reversed-Z ECEF frustum planes from
    /// `stamp` at physical `[width, height]` with `pixel_ratio = 1.0`.
    #[cfg(test)]
    pub(crate) fn from_stamp(stamp: &ConformalFrameStamp, viewport_px: [u32; 2]) -> Self {
        Self::from_stamp_scaled(stamp, viewport_px, 1.0)
    }

    /// Builds a traversal camera using logical viewport height (`height_px / pixel_ratio`) so
    /// HiDPI / Retina displays do not pull 4× higher LOD tile budgets than 1× displays.
    pub(crate) fn from_stamp_scaled(
        stamp: &ConformalFrameStamp,
        viewport_px: [u32; 2],
        pixel_ratio: f64,
    ) -> Self {
        let eye_geo = Geodetic::from_degrees(
            stamp.anchor.lat_deg,
            stamp.anchor.lon_deg,
            stamp.anchor.altitude_msl_m + stamp.geoid_undulation_m,
        );
        let eye_ecef = geodetic_to_ecef(&eye_geo);
        let frustum = &stamp.external_view.frustum;
        let v_span = (frustum.top + frustum.bottom).abs().max(1e-4);
        let [_, height_px] = viewport_px;
        let scale = if pixel_ratio.is_finite() {
            pixel_ratio.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let logical_height = f64::from(height_px.max(1)) / scale;
        let sse_denom = logical_height / v_span;
        let far_m = frustum.far.clamp(1_000.0, MAX_3DTILES_FAR_M);
        let ecef_from_anchor = LocalFrame::at(&eye_geo).enu_to_ecef();

        let view_cols: &[[f64; 4]; 4] = stamp.external_view.view.as_ref();
        let view = DMat4::from_cols_array_2d(view_cols);
        let fwd_enu = (-view.row(2).truncate())
            .try_normalize()
            .unwrap_or(DVec3::Y);
        let forward_ecef = (ecef_from_anchor * fwd_enu)
            .try_normalize()
            .unwrap_or(DVec3::X);

        let m = clip_from_anchor_enu(stamp);
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let to_ecef_plane = |p: DVec4| -> DVec4 {
            let len = p.truncate().length();
            let norm = if len > 1e-12 { p / len } else { p };
            let n_ecef = ecef_from_anchor * norm.truncate();
            let d_ecef = norm.w - n_ecef.dot(eye_ecef);
            DVec4::new(n_ecef.x, n_ecef.y, n_ecef.z, d_ecef)
        };
        let planes_ecef = [
            to_ecef_plane(r3 + r0), // left:   x + w >= 0
            to_ecef_plane(r3 - r0), // right:  w - x >= 0
            to_ecef_plane(r3 + r1), // bottom: y + w >= 0
            to_ecef_plane(r3 - r1), // top:    w - y >= 0
            to_ecef_plane(r2),      // far:    z >= 0 (reversed Z)
            to_ecef_plane(r3 - r2), // near:   w - z >= 0 (reversed Z)
        ];

        Self {
            eye_ecef,
            forward_ecef,
            sse_denom,
            far_m,
            planes_ecef,
        }
    }

    /// Returns a lookahead camera shifted `distance_m` forward along the view direction for RAM prefetch.
    pub(crate) fn lookahead(&self, distance_m: f64) -> Self {
        let shift = self.forward_ecef * distance_m;
        let planes_ecef = self.planes_ecef.map(|plane| {
            let n = plane.truncate();
            DVec4::new(n.x, n.y, n.z, plane.w - n.dot(shift))
        });
        Self {
            eye_ecef: self.eye_ecef + shift,
            forward_ecef: self.forward_ecef,
            sse_denom: self.sse_denom,
            far_m: self.far_m,
            planes_ecef,
        }
    }

    /// Returns `true` if `obb` intersects the 6-plane ECEF camera frustum within `far_m`.
    pub(crate) fn obb_visible(&self, obb: &BoundingObb) -> bool {
        let dist = obb.distance_to_point(self.eye_ecef);
        if dist <= 0.0 {
            return true;
        }
        if dist > self.far_m {
            return false;
        }
        let center = obb.center_ecef;
        for plane in self.planes_ecef {
            let n = plane.truncate();
            let eff_r = match obb.half_axes {
                Some([ex, ey, ez]) => n.dot(ex).abs() + n.dot(ey).abs() + n.dot(ez).abs(),
                None => obb.radius_m,
            };
            if n.dot(center) + plane.w < -(eff_r + 160.0) {
                return false;
            }
        }
        true
    }

    /// Computes screen-space error in pixels using point-to-OBB distance.
    pub(crate) fn sse_px(&self, obb: &BoundingObb, geometric_error: f64) -> f64 {
        if geometric_error <= 0.0 {
            return 0.0;
        }
        let dist = obb.distance_to_point(self.eye_ecef).max(1.0);
        (geometric_error * self.sse_denom) / dist
    }
}

/// Traverses `nodes` starting at `root_idx`, returning draw picks and missing-content fetches.
pub(crate) fn select_tiles<N: TileTreeNode>(
    nodes: &[N],
    root_idx: usize,
    camera: &TraversalCamera,
    max_sse_px: f64,
    out: &mut Vec<TraversalPick>,
) {
    let _ = DMat3::IDENTITY;
    let mut draws = Vec::new();
    let _ready = visit_tile(nodes, root_idx, camera, max_sse_px, out, &mut draws);
    out.extend(draws.into_iter().map(TraversalPick::Draw));
}

/// Returns `true` when this tile (or its selected replacement subtree) can render completely.
fn visit_tile<N: TileTreeNode>(
    nodes: &[N],
    idx: usize,
    camera: &TraversalCamera,
    max_sse_px: f64,
    fetches: &mut Vec<TraversalPick>,
    draws: &mut Vec<usize>,
) -> bool {
    let Some(node) = nodes.get(idx) else {
        return true;
    };
    if !camera.obb_visible(node.obb()) || node.water_pruned() {
        return true;
    }
    let children = node.children();
    let sse = camera.sse_px(node.obb(), node.geometric_error());
    let container_descend = !node.has_content() && !children.is_empty();
    let want_refine = container_descend || (sse > max_sse_px && !children.is_empty());
    if !want_refine {
        return leaf_pick(node, idx, sse, fetches, draws);
    }

    match node.refine() {
        Refine::Add => {
            if node.has_content() {
                if node.content_ready() {
                    draws.push(idx);
                } else {
                    fetches.push(TraversalPick::Fetch { idx, sse_px: sse });
                }
            }
            for &child in children {
                let _ = visit_tile(nodes, child, camera, max_sse_px, fetches, draws);
            }
            true
        }
        Refine::Replace => {
            let mark = draws.len();
            let mut all_ready = true;
            for &child in children {
                if !visit_tile(nodes, child, camera, max_sse_px, fetches, draws) {
                    all_ready = false;
                }
            }
            let added = draws.len() > mark;
            if all_ready
                && (added
                    || children
                        .iter()
                        .all(|&c| is_culled_or_empty(nodes, c, camera)))
            {
                return true;
            }
            // Hold a fine urban parent (`<= 80 m` error) whole until ALL visible children finish
            // GPU upload, avoiding missing-water-sibling holes and exposed tile skirts.
            if node.has_content()
                && node.content_ready()
                && node.geometric_error() <= ATOMIC_REPLACE_MAX_ERROR_M
            {
                draws.truncate(mark);
                draws.push(idx);
                return true;
            }
            // Coarse/container nodes still preserve ready high-res children rather than regressing.
            if added {
                return false;
            }
            if node.has_content() && node.content_ready() {
                draws.push(idx);
                return true;
            }
            false
        }
    }
}

fn leaf_pick<N: TileTreeNode>(
    node: &N,
    idx: usize,
    sse: f64,
    fetches: &mut Vec<TraversalPick>,
    draws: &mut Vec<usize>,
) -> bool {
    if !node.has_content() {
        return true;
    }
    if node.content_ready() {
        draws.push(idx);
        true
    } else {
        fetches.push(TraversalPick::Fetch { idx, sse_px: sse });
        false
    }
}

fn is_culled_or_empty<N: TileTreeNode>(nodes: &[N], idx: usize, camera: &TraversalCamera) -> bool {
    let Some(node) = nodes.get(idx) else {
        return true;
    };
    !camera.obb_visible(node.obb()) || (!node.has_content() && node.children().is_empty())
}
