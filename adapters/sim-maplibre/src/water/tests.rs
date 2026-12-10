use glam::DVec3;
use sim_core::{CameraMount, SimInstant, VehicleState};
use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};

mod bridges;

use super::{
    OsmWaterMask, WaterWeatherParams, atmosphere_colors, gpu::WaterPassGpu, mask::WATER_TILE_ZOOM,
    mvt::decode_mvt_water_polygons, triangulate::build_water_tile_mesh,
    triangulate::earth_radius_m, triangulate::tile_uv_to_geodetic,
};
use crate::google_3dtiles::tileset::{BoundingObb, Refine};
use crate::google_3dtiles::traversal::{
    TileTreeNode, TraversalCamera, TraversalPick, select_tiles,
};
use crate::{conformal_stamp_from_vehicle, symmetric_frustum};

pub(super) fn push_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

pub(super) fn push_len_field(out: &mut Vec<u8>, field_num: u64, payload: &[u8]) {
    push_varint(out, (field_num << 3) | 2);
    push_varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

pub(super) fn push_varint_field(out: &mut Vec<u8>, field_num: u64, v: u64) {
    push_varint(out, field_num << 3);
    push_varint(out, v);
}

pub(super) fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

pub(super) fn cmd_header(id: u64, count: u64) -> u64 {
    (id & 0x7) | (count << 3)
}

fn encode_ring(ring: &[[i64; 2]], geom: &mut Vec<u64>, cx: &mut i64, cy: &mut i64) {
    geom.push(cmd_header(1, 1));
    geom.push(zigzag(ring[0][0] - *cx));
    geom.push(zigzag(ring[0][1] - *cy));
    *cx = ring[0][0];
    *cy = ring[0][1];
    if ring.len() > 1 {
        geom.push(cmd_header(2, (ring.len() - 1) as u64));
        for pt in &ring[1..] {
            geom.push(zigzag(pt[0] - *cx));
            geom.push(zigzag(pt[1] - *cy));
            *cx = pt[0];
            *cy = pt[1];
        }
    }
    geom.push(cmd_header(7, 1));
}

fn encode_feature(tags: &[u64], rings: &[&[[i64; 2]]]) -> Vec<u8> {
    let mut tags_packed = Vec::new();
    for &t in tags {
        push_varint(&mut tags_packed, t);
    }
    let mut geom_ints = Vec::new();
    let (mut cx, mut cy) = (0_i64, 0_i64);
    for ring in rings {
        encode_ring(ring, &mut geom_ints, &mut cx, &mut cy);
    }
    let mut geom_packed = Vec::new();
    for g in geom_ints {
        push_varint(&mut geom_packed, g);
    }
    let mut feat = Vec::new();
    push_len_field(&mut feat, 2, &tags_packed);
    push_varint_field(&mut feat, 3, 3); // POLYGON
    push_len_field(&mut feat, 4, &geom_packed);
    feat
}

pub(super) fn encode_value_str(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    push_len_field(&mut out, 1, s.as_bytes());
    out
}

pub(super) fn encode_value_int(v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    push_varint_field(&mut out, 4, v);
    out
}

#[test]
fn mvt_decoder_extracts_permanent_water_and_island_holes_skipping_other_layers() {
    // Non-water layer should be skipped completely.
    let mut bldg_layer = Vec::new();
    push_len_field(&mut bldg_layer, 1, b"building");
    push_varint_field(&mut bldg_layer, 5, 4096);
    push_len_field(
        &mut bldg_layer,
        2,
        &encode_feature(&[], &[&[[0, 0], [100, 0], [100, 100]]]),
    );

    // Water layer: keys=[class, intermittent], vals=["river", 1, "swimming_pool"]
    let mut water_layer = Vec::new();
    push_len_field(&mut water_layer, 1, b"water");
    push_len_field(&mut water_layer, 3, b"class");
    push_len_field(&mut water_layer, 3, b"intermittent");
    push_len_field(&mut water_layer, 4, &encode_value_str("river"));
    push_len_field(&mut water_layer, 4, &encode_value_int(1));
    push_len_field(&mut water_layer, 4, &encode_value_str("swimming_pool"));
    push_varint_field(&mut water_layer, 5, 4096);

    // Feature 1: permanent exterior CW in +Y-down + interior island CCW
    let ext = [[0, 0], [4096, 0], [4096, 4096], [0, 4096]];
    let hole = [[1024, 1024], [1024, 2048], [2048, 2048], [2048, 1024]];
    push_len_field(
        &mut water_layer,
        2,
        &encode_feature(&[0, 0], &[&ext, &hole]),
    );
    // Feature 2: intermittent (must skip)
    push_len_field(&mut water_layer, 2, &encode_feature(&[1, 1], &[&ext]));
    // Feature 3: swimming_pool (must skip)
    push_len_field(&mut water_layer, 2, &encode_feature(&[0, 2], &[&ext]));

    let mut tile_bytes = Vec::new();
    push_len_field(&mut tile_bytes, 3, &bldg_layer);
    push_len_field(&mut tile_bytes, 3, &water_layer);

    let polys = decode_mvt_water_polygons(&tile_bytes);
    assert_eq!(polys.len(), 1);
    assert_eq!(polys[0].exterior.len(), 4);
    assert_eq!(polys[0].holes.len(), 1);
    assert_eq!(polys[0].holes[0].len(), 4);
}

#[test]
fn triangulation_clips_to_tile_preserves_island_hole_and_builds_mask() {
    let poly = super::mvt::WaterPolygon {
        // Extends beyond [0, 4096] tile buffer
        exterior: vec![
            [-128.0, -128.0],
            [4224.0, -128.0],
            [4224.0, 4224.0],
            [-128.0, 4224.0],
        ],
        // Central island hole covering [1536..2560]^2 (cells ~24..40)
        holes: vec![vec![
            [1536.0, 1536.0],
            [1536.0, 2560.0],
            [2560.0, 2560.0],
            [2560.0, 1536.0],
        ]],
        extent: 4096.0,
    };

    let tile = build_water_tile_mesh(13, 2411, 3080, &[poly], &[], earth_radius_m())
        .expect("triangulated tile mesh");
    assert!(!tile.vertices.is_empty());
    assert_eq!(tile.indices.len() % 3, 0);
    for v in &tile.vertices {
        assert!(v.position.iter().all(|c| c.is_finite()));
        assert!(v.position[0].abs() < 3_500.0 && v.position[1].abs() < 3_500.0);
    }
    // Outer water corner cell (4, 4) covered; island center cell (32, 32) clear.
    assert_ne!(tile.mask_64[4] & (1_u64 << 4), 0);
    assert_eq!(tile.mask_64[32] & (1_u64 << 32), 0);
}

#[test]
fn water_mask_prunes_low_open_water_and_keeps_bridges_shorelines_and_lakes() {
    let mut mask = OsmWaterMask::default();
    let cx = 2411_u32;
    let cy = 3080_u32;
    for dy in -1_i32..=1 {
        for dx in -1_i32..=1 {
            mask.insert_tile(
                WATER_TILE_ZOOM,
                (cx as i32 + dx) as u32,
                (cy as i32 + dy) as u32,
                [u64::MAX; 64],
            );
        }
    }
    // Turn eastern edge neighbor (cx+1) into land on its west column -> shoreline!
    let mut shore_neighbor = [u64::MAX; 64];
    for row in &mut shore_neighbor {
        *row &= !1_u64;
    }
    mask.insert_tile(WATER_TILE_ZOOM, cx + 1, cy, shore_neighbor);

    let center_geo = tile_uv_to_geodetic(WATER_TILE_ZOOM, cx, cy, 0.5, 0.5);
    let make_obb = |geo: Geodetic, half_horiz_m: f64, half_up_m: f64| {
        let f = LocalFrame::at(&geo);
        BoundingObb {
            center_ecef: geodetic_to_ecef(&geo),
            half_axes: Some([
                f.east() * half_horiz_m,
                f.north() * half_horiz_m,
                f.up() * half_up_m,
            ]),
            radius_m: (2.0 * half_horiz_m * half_horiz_m + half_up_m * half_up_m).sqrt(),
        }
    };

    // 1. Low open-water tile at center -> PRUNED
    let open_water = make_obb(center_geo, 60.0, 3.0);
    assert!(mask.is_pure_open_water(&open_water, 12.0, 0.0));

    // 2. Verrazzano Bridge tower / deck over open water (max height 211 m) -> PRESERVED
    let mut bridge_geo = center_geo;
    bridge_geo.height_m = 100.0;
    let bridge = make_obb(bridge_geo, 60.0, 115.0);
    assert!(!mask.is_pure_open_water(&bridge, 12.0, 0.0));

    // 3. Elevated inland lake / reservoir (+36 m MSL) -> PRESERVED
    let mut lake_geo = center_geo;
    lake_geo.height_m = 36.0;
    let lake = make_obb(lake_geo, 60.0, 2.0);
    assert!(!mask.is_pure_open_water(&lake, 12.0, 0.0));

    // 4. Mid-LOD container (ge = 120 m) -> PRUNED; coarse container (ge = 180 m) -> PRESERVED
    assert!(mask.is_pure_open_water(&open_water, 120.0, 0.0));
    assert!(!mask.is_pure_open_water(&open_water, 180.0, 0.0));

    // 5. Shoreline OBB within 80 m of non-water neighbor -> PRESERVED by 2-cell erosion
    let near_east_shore = tile_uv_to_geodetic(WATER_TILE_ZOOM, cx, cy, 0.99, 0.5);
    let shore_obb = make_obb(near_east_shore, 40.0, 2.0);
    assert!(!mask.is_pure_open_water(&shore_obb, 8.0, 0.0));
}

struct PrunedNode<'a> {
    obb: BoundingObb,
    ge: f64,
    ready: bool,
    pruned: bool,
    children: &'a [usize],
}

impl TileTreeNode for PrunedNode<'_> {
    fn obb(&self) -> &BoundingObb {
        &self.obb
    }
    fn geometric_error(&self) -> f64 {
        self.ge
    }
    fn refine(&self) -> Refine {
        Refine::Replace
    }
    fn has_content(&self) -> bool {
        true
    }
    fn content_ready(&self) -> bool {
        self.ready
    }
    fn children(&self) -> &[usize] {
        self.children
    }
    fn water_pruned(&self) -> bool {
        self.pruned
    }
}

#[test]
fn traversal_skips_water_pruned_child_without_stalling_replace_parent() {
    let anchor = Geodetic::from_degrees(40.60, -74.04, 260.0);
    let ecef = geodetic_to_ecef(&anchor) + LocalFrame::at(&anchor).north() * 600.0;
    let vehicle = VehicleState::level_flight(&anchor, 0.0, 60.0);
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &CameraMount::forward_nose(DVec3::ZERO),
        DVec3::ZERO,
        symmetric_frustum(60.0_f64.to_radians(), 800, 600, 0.25, 300_000.0).unwrap(),
        0.0,
    )
    .unwrap();
    let cam = TraversalCamera::from_stamp(&stamp, [800, 600]);
    const CHILDREN: [usize; 2] = [1, 2];
    let tree = [
        PrunedNode {
            obb: BoundingObb::sphere(ecef, 80.0),
            ge: 16.0,
            ready: true,
            pruned: false,
            children: &CHILDREN,
        },
        PrunedNode {
            obb: BoundingObb::sphere(ecef, 40.0),
            ge: 4.0,
            ready: true,
            pruned: false,
            children: &[],
        },
        PrunedNode {
            obb: BoundingObb::sphere(ecef, 40.0),
            ge: 4.0,
            ready: false,
            pruned: true,
            children: &[],
        },
    ];
    let mut picks = Vec::new();
    select_tiles(&tree, 0, &cam, 12.0, &mut picks);
    assert!(picks.contains(&TraversalPick::Draw(1)));
    assert!(!picks.contains(&TraversalPick::Draw(0)));
    assert!(
        !picks
            .iter()
            .any(|p| matches!(p, TraversalPick::Fetch { idx: 2, .. }))
    );
}

#[test]
fn atmosphere_and_weather_link_dawn_noon_dusk_night_and_overcast() {
    let clear = WaterWeatherParams::default();
    let noon = atmosphere_colors(
        DVec3::new(0.0, -0.4, 0.91).normalize(),
        None,
        1.0,
        1.0,
        clear,
    );
    let dusk = atmosphere_colors(
        DVec3::new(-1.0, 0.0, 0.03).normalize(),
        None,
        0.45,
        1.0,
        clear,
    );
    let night_dark = atmosphere_colors(DVec3::new(0.0, 0.0, -0.5), None, 0.0, 1.0, clear);
    let night_moon = atmosphere_colors(
        DVec3::new(0.0, 0.0, -0.5),
        Some(DVec3::new(0.2, 0.5, 0.6).normalize()),
        0.0,
        1.0,
        clear,
    );
    let overcast = atmosphere_colors(
        DVec3::new(0.0, -0.4, 0.91).normalize(),
        None,
        1.0,
        1.0,
        WaterWeatherParams {
            cloud_cover: 0.95,
            fog_extinction_per_m: 0.0005,
            ..clear
        },
    );

    assert!(noon.sun_rgb[0] > dusk.sun_rgb[0]);
    assert!(
        dusk.horizon_rgb[0] > dusk.horizon_rgb[2],
        "warm twilight horizon"
    );
    assert!(night_moon.horizon_rgb[2] > night_dark.horizon_rgb[2]);
    assert!(overcast.sun_rgb[0] < noon.sun_rgb[0]);
    assert!((overcast.extinction_per_m - 0.0005).abs() < 1e-7);
}

#[test]
fn water_pipelines_compile_headlessly_with_stencil() {
    let Some(gpu) = crate::tests::gpu::try_host_gpu() else {
        return;
    };
    let pass_gpu = WaterPassGpu::new(
        &gpu.device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureFormat::Depth24PlusStencil8,
        4,
    );
    assert!(pass_gpu.pipelines.cutout.is_some());
    assert!(pass_gpu.pipelines.surface_cutout.is_some());
}
