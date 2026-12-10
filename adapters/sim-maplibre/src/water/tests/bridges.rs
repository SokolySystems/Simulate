use glam::DVec3;

use super::super::{
    mvt::{MvtBridgeSegment, WaterPolygon, decode_mvt_water_tile},
    triangulate::{build_water_tile_mesh, earth_radius_m},
};
use super::{
    cmd_header, encode_value_int, encode_value_str, push_len_field, push_varint, push_varint_field,
    zigzag,
};

fn encode_linestring_feature(tags: &[u64], pts: &[[i64; 2]]) -> Vec<u8> {
    let mut tags_packed = Vec::new();
    for &t in tags {
        push_varint(&mut tags_packed, t);
    }
    let mut geom_ints = Vec::new();
    geom_ints.push(cmd_header(1, 1));
    geom_ints.push(zigzag(pts[0][0]));
    geom_ints.push(zigzag(pts[0][1]));
    let (mut cx, mut cy) = (pts[0][0], pts[0][1]);
    if pts.len() > 1 {
        geom_ints.push(cmd_header(2, (pts.len() - 1) as u64));
        for pt in &pts[1..] {
            geom_ints.push(zigzag(pt[0] - cx));
            geom_ints.push(zigzag(pt[1] - cy));
            cx = pt[0];
            cy = pt[1];
        }
    }
    let mut geom_packed = Vec::new();
    for g in geom_ints {
        push_varint(&mut geom_packed, g);
    }
    let mut feat = Vec::new();
    push_len_field(&mut feat, 2, &tags_packed);
    push_varint_field(&mut feat, 3, 2); // LINESTRING
    push_len_field(&mut feat, 4, &geom_packed);
    feat
}

#[test]
fn decodes_transportation_motorway_bridge_and_skips_tunnels() {
    let mut layer = Vec::new();
    push_len_field(&mut layer, 1, b"transportation");
    push_len_field(&mut layer, 3, b"class");
    push_len_field(&mut layer, 3, b"brunnel");
    push_len_field(&mut layer, 3, b"layer");
    push_len_field(&mut layer, 4, &encode_value_str("motorway")); // val 0
    push_len_field(&mut layer, 4, &encode_value_str("bridge")); // val 1
    push_len_field(&mut layer, 4, &encode_value_str("tunnel")); // val 2
    push_len_field(&mut layer, 4, &encode_value_str("rail")); // val 3
    push_len_field(&mut layer, 4, &encode_value_int(1)); // val 4
    push_varint_field(&mut layer, 5, 4096);

    push_len_field(
        &mut layer,
        2,
        &encode_linestring_feature(&[0, 0, 1, 1], &[[500, 2048], [3500, 2048]]),
    );
    push_len_field(
        &mut layer,
        2,
        &encode_linestring_feature(&[0, 0, 1, 2], &[[500, 1024], [3500, 1024]]),
    );
    push_len_field(
        &mut layer,
        2,
        &encode_linestring_feature(&[0, 3, 2, 4], &[[2048, 500], [2048, 3500]]),
    );

    let mut tile_bytes = Vec::new();
    push_len_field(&mut tile_bytes, 3, &layer);

    let decoded = decode_mvt_water_tile(&tile_bytes);
    assert_eq!(decoded.bridges.len(), 2);
    assert!((decoded.bridges[0].half_width_m - 22.0).abs() < 1e-6);
    assert!((decoded.bridges[1].half_width_m - 9.5).abs() < 1e-6);
}

#[test]
fn bridge_extrusion_builds_ccw_mesh_and_clears_mask_64() {
    let water = WaterPolygon {
        exterior: vec![[0.0, 0.0], [4096.0, 0.0], [4096.0, 4096.0], [0.0, 4096.0]],
        holes: Vec::new(),
        extent: 4096.0,
    };
    let bridge = MvtBridgeSegment {
        points: vec![[512.0, 2048.0], [3584.0, 2048.0]],
        extent: 4096.0,
        half_width_m: 22.0,
        is_polygon: false,
    };
    let tile = build_water_tile_mesh(13, 2411, 3080, &[water], &[bridge], earth_radius_m())
        .expect("tile with bridge");

    assert!(!tile.bridge_vertices.is_empty());
    assert_eq!(tile.bridge_indices.len() % 3, 0);
    for &tri in tile.bridge_indices.as_chunks::<3>().0 {
        let p0 = DVec3::from_array(
            tile.bridge_vertices[tri[0] as usize]
                .position
                .map(f64::from),
        );
        let p1 = DVec3::from_array(
            tile.bridge_vertices[tri[1] as usize]
                .position
                .map(f64::from),
        );
        let p2 = DVec3::from_array(
            tile.bridge_vertices[tri[2] as usize]
                .position
                .map(f64::from),
        );
        assert!((p1 - p0).cross(p2 - p0).z > 0.0);
    }
    // Cell (4, 4) far from bridge keeps water bit; cell (32, 32) on bridge midline is cleared.
    assert_ne!(tile.mask_64[4] & (1_u64 << 4), 0);
    assert_eq!(tile.mask_64[32] & (1_u64 << 32), 0);
}
