#[cfg(test)]
mod ny_skyline;

use std::time::Duration;

use draco_core::{
    data_buffer::DataBuffer,
    draco_types::DataType,
    encoder_buffer::EncoderBuffer,
    encoder_options::EncoderOptions,
    geometry_attribute::{GeometryAttributeType, PointAttribute},
    mesh::Mesh,
    mesh_encoder::MeshEncoder,
};
use glam::{DMat4, DVec3};
use image::{ImageBuffer, Rgba};
use sim_core::{CameraMount, SimInstant, VehicleState};
use sim_geo::{Geodetic, LocalFrame, geodetic_to_ecef};

use super::{
    GoogleTilesAuth, GoogleTilesConfig, GoogleTilesStatus, SecretString,
    auth::{apply_auth_url, redact_url, resolve_child_uri},
    glb::decode_glb_tile,
    manager::aggregate_copyrights,
    tileset::{BoundingObb, TilesetFile},
    traversal::{TraversalCamera, TraversalNode, TraversalPick, select_tiles},
};
use crate::{
    CockpitDeviceTier, SceneryEndpoints, SharedMapRuntime, TruthSceneConfig, TruthSceneFrame,
    TruthSceneMap, TruthSlotMask, UsdAircraftAsset, conformal_stamp_from_vehicle,
    symmetric_frustum, truth_real_world_style,
};

fn build_glb(json_str: &str, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = json_str.as_bytes().to_vec();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x4654_6C67_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942_u32.to_le_bytes());
    out.extend_from_slice(&bin_bytes);
    out
}

fn encode_png_rgba(rgba: [u8; 4]) -> Vec<u8> {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(4, 4, Rgba(rgba));
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

#[test]
fn secret_redaction_never_leaks_key_or_token() {
    let api_secret = "AIzaSySecretKey_1234567890_XYZ";
    let bearer_secret = "ya29.super_secret_oauth_token_ABC";
    let cfg_key = GoogleTilesConfig::byok(SecretString::new(api_secret));
    let cfg_oauth =
        GoogleTilesConfig::oauth_bearer(SecretString::new(bearer_secret), "proj-123".into());

    let dbg_key = format!("{cfg_key:?}");
    let dbg_oauth = format!("{cfg_oauth:?}");
    assert!(!dbg_key.contains(api_secret));
    assert!(!dbg_oauth.contains(bearer_secret));
    assert!(dbg_key.contains("<redacted>"));
    assert!(dbg_oauth.contains("<redacted>"));

    let full = apply_auth_url(
        "https://tile.googleapis.com/v1/3dtiles/datasets/CgA/tile.glb?session=S_SECRET",
        &cfg_key.auth,
    );
    assert!(full.contains("session=S_SECRET"));
    assert!(full.contains(&format!("key={api_secret}")));

    let redacted = redact_url(&full);
    assert!(!redacted.contains(api_secret));
    assert!(!redacted.contains("S_SECRET"));
    assert!(redacted.contains("key=<redacted>"));
    assert!(redacted.contains("session=<redacted>"));
}

#[test]
fn child_uri_resolution_preserves_session_and_auth() {
    let base = "https://tile.googleapis.com/v1/3dtiles/root.json?key=MY_KEY";
    let resolved = resolve_child_uri(
        base,
        "/v1/3dtiles/datasets/CgA/files/UlRPVEY.json?session=CIqhrPOF",
        None,
    )
    .unwrap();
    assert_eq!(
        resolved,
        "https://tile.googleapis.com/v1/3dtiles/datasets/CgA/files/UlRPVEY.json?session=CIqhrPOF"
    );

    let child_glb = resolve_child_uri(&resolved, "tile_0.glb", Some("CIqhrPOF")).unwrap();
    assert_eq!(
        child_glb,
        "https://tile.googleapis.com/v1/3dtiles/datasets/CgA/files/tile_0.glb?session=CIqhrPOF"
    );

    let with_key = apply_auth_url(
        &child_glb,
        &GoogleTilesAuth::ApiKey(SecretString::new("MY_KEY")),
    );
    assert!(with_key.ends_with("session=CIqhrPOF&key=MY_KEY"));

    let with_oauth = apply_auth_url(
        &child_glb,
        &GoogleTilesAuth::OAuthBearer {
            access_token: SecretString::new("TOK"),
            user_project: "proj".into(),
        },
    );
    assert!(!with_oauth.contains("key="));
}

#[test]
fn tileset_sse_and_replace_fallback() {
    let anchor = Geodetic::from_degrees(39.13, -75.47, 600.0);
    let eye_ecef = geodetic_to_ecef(&anchor);
    let local = LocalFrame::at(&anchor);
    let ecef = eye_ecef + local.north() * 120.0;
    let json = format!(
        r#"{{
            "asset": {{ "version": "1.0" }},
            "geometricError": 500.0,
            "root": {{
                "boundingVolume": {{ "sphere": [{}, {}, {}, 80.0] }},
                "geometricError": 200.0,
                "refine": "REPLACE",
                "content": {{ "uri": "parent.glb?session=S1" }},
                "children": [{{
                    "boundingVolume": {{ "sphere": [{}, {}, {}, 40.0] }},
                    "geometricError": 10.0,
                    "content": {{ "uri": "child.glb?session=S1" }}
                }}]
            }}
        }}"#,
        ecef.x, ecef.y, ecef.z, ecef.x, ecef.y, ecef.z
    );
    let file: TilesetFile = serde_json::from_str(&json).unwrap();
    let (center, radius) = file
        .root
        .bounding_volume
        .bounding_sphere_ecef(DMat4::IDENTITY)
        .unwrap();
    assert!((center - ecef).length() < 1e-3);
    assert!((radius - 80.0).abs() < 1e-3);

    let vehicle = VehicleState::level_flight(&anchor, 0.0, 60.0);
    let mount = CameraMount::forward_nose(DVec3::ZERO);
    let frustum = symmetric_frustum(60.0_f64.to_radians(), 800, 600, 0.25, 300_000.0).unwrap();
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &mount,
        DVec3::ZERO,
        frustum,
        0.0,
    )
    .unwrap();
    let cam = TraversalCamera::from_stamp(&stamp, [800, 600]);
    let children = [1_usize];
    let nodes_pending = [
        TraversalNode {
            obb: BoundingObb::sphere(ecef, 80.0),
            geometric_error: 200.0,
            refine: super::tileset::Refine::Replace,
            has_content: true,
            content_ready: true,
            children: &children,
        },
        TraversalNode {
            obb: BoundingObb::sphere(ecef, 40.0),
            geometric_error: 10.0,
            refine: super::tileset::Refine::Replace,
            has_content: true,
            content_ready: false,
            children: &[],
        },
    ];
    let mut picks = Vec::new();
    select_tiles(&nodes_pending, 0, &cam, 16.0, &mut picks);
    // Parent draws as fallback while missing child is scheduled for fetch.
    assert!(picks.contains(&TraversalPick::Draw(0)));
    assert!(
        picks
            .iter()
            .any(|p| matches!(p, TraversalPick::Fetch { idx: 1, .. }))
    );
}

#[test]
fn refine_replace_keeps_ready_children_without_regress() {
    let anchor = Geodetic::from_degrees(40.70, -74.01, 200.0);
    let ecef = geodetic_to_ecef(&anchor) + LocalFrame::at(&anchor).north() * 400.0;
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
    let node = |r, ge, ready, children| TraversalNode {
        obb: BoundingObb::sphere(ecef, r),
        geometric_error: ge,
        refine: super::tileset::Refine::Replace,
        has_content: true,
        content_ready: ready,
        children,
    };
    let two_children = [1_usize, 2_usize];
    let nodes = [
        node(80.0, 200.0, true, &two_children),
        node(40.0, 10.0, true, &[]),
        node(40.0, 10.0, false, &[]),
    ];
    let mut picks = Vec::new();
    select_tiles(&nodes, 0, &cam, 12.0, &mut picks);
    assert!(picks.contains(&TraversalPick::Draw(1)));
    assert!(!picks.contains(&TraversalPick::Draw(0)));
    assert!(
        picks
            .iter()
            .any(|p| matches!(p, TraversalPick::Fetch { idx: 2, .. }))
    );
    let _ahead = cam.lookahead(1_200.0);
}

fn build_draco_triangle_bytes() -> (Vec<u8>, u32, u32) {
    let mut mesh = Mesh::new();
    mesh.set_num_points(3);
    mesh.set_num_faces(1);
    mesh.set_face_from_indices(0, [0, 1, 2]);

    let mut pos = PointAttribute::new();
    pos.init(
        GeometryAttributeType::Position,
        3,
        DataType::Float32,
        false,
        3,
    );
    pos.buffer_mut()
        .update_f32s_le(0, &[0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0]);
    let pos_id = mesh.add_attribute(pos) as u32;

    let mut uv = PointAttribute::new();
    uv.init(
        GeometryAttributeType::TexCoord,
        2,
        DataType::Float32,
        false,
        3,
    );
    uv.buffer_mut()
        .update_f32s_le(0, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let uv_id = mesh.add_attribute(uv) as u32;

    let mut encoder = MeshEncoder::new();
    encoder.set_mesh(mesh);
    let mut enc_buf = EncoderBuffer::new();
    encoder
        .encode(&EncoderOptions::new(), &mut enc_buf)
        .unwrap();
    (enc_buf.data().to_vec(), pos_id, uv_id)
}

#[test]
fn glb_uncompressed_and_draco_decode() {
    let (draco_bytes, pos_id, uv_id) = build_draco_triangle_bytes();
    let png_bytes = encode_png_rgba([20, 220, 40, 255]);

    let draco_len = draco_bytes.len();
    let png_offset = (draco_len + 3) & !3;
    let png_len = png_bytes.len();
    let mut bin = Vec::with_capacity(png_offset + png_len);
    bin.extend_from_slice(&draco_bytes);
    bin.resize(png_offset, 0);
    bin.extend_from_slice(&png_bytes);

    let rtc = geodetic_to_ecef(&Geodetic::from_degrees(40.70, -74.01, 100.0));
    let json = format!(
        r#"{{
            "asset": {{ "version": "2.0", "copyright": "Google; Maxar Technologies" }},
            "extensions": {{ "CESIUM_RTC": {{ "center": [{}, {}, {}] }} }},
            "scene": 0,
            "scenes": [{{ "nodes": [0] }}],
            "nodes": [{{ "mesh": 0 }}],
            "meshes": [{{
                "primitives": [{{
                    "attributes": {{ "POSITION": 0, "TEXCOORD_0": 1 }},
                    "material": 0,
                    "extensions": {{
                        "KHR_draco_mesh_compression": {{
                            "bufferView": 0,
                            "attributes": {{ "POSITION": {pos_id}, "TEXCOORD_0": {uv_id} }}
                        }}
                    }}
                }}]
            }}],
            "materials": [{{ "pbrMetallicRoughness": {{ "baseColorTexture": {{ "index": 0 }} }} }}],
            "textures": [{{ "source": 0 }}],
            "images": [{{ "bufferView": 1, "mimeType": "image/png" }}],
            "bufferViews": [
                {{ "buffer": 0, "byteOffset": 0, "byteLength": {draco_len} }},
                {{ "buffer": 0, "byteOffset": {png_offset}, "byteLength": {png_len} }}
            ],
            "accessors": [
                {{ "componentType": 5126, "count": 3, "type": "VEC3" }},
                {{ "componentType": 5126, "count": 3, "type": "VEC2" }}
            ]
        }}"#,
        rtc.x, rtc.y, rtc.z
    );

    let glb = build_glb(&json, &bin);
    let decoded = decode_glb_tile(&glb, DMat4::IDENTITY).unwrap();
    assert_eq!(
        decoded.copyright.as_deref(),
        Some("Google; Maxar Technologies")
    );
    assert_eq!(decoded.primitives.len(), 1);
    let prim = &decoded.primitives[0];
    assert_eq!(prim.vertices.len(), 3);
    assert_eq!(prim.indices, vec![0, 1, 2]);
    assert_eq!(prim.mips[0].width, 4);
    assert_eq!(prim.mips[0].height, 4);
    assert!(prim.mips.len() >= 2);
    assert_eq!(&prim.mips[0].rgba[..4], &[20, 220, 40, 255]);
    let anchor_ecef = geodetic_to_ecef(&prim.anchor_geo);
    assert!((anchor_ecef.x - (rtc.x + 10.0 / 3.0)).abs() < 1e-2);
    assert!((anchor_ecef.y - rtc.y).abs() < 1e-2);
    assert!((anchor_ecef.z - (rtc.z + 10.0 / 3.0)).abs() < 1e-2);

    let agg = aggregate_copyrights(&[decoded.copyright.as_deref()], true);
    assert_eq!(agg, "Google, Maxar Technologies");
    let _ = (DataBuffer::new(), GoogleTilesStatus::Disabled);
}

fn build_green_quad_glb(tile_center: DVec3) -> Vec<u8> {
    let positions: [[f32; 3]; 4] = [
        [-100.0, 0.0, -100.0],
        [100.0, 0.0, -100.0],
        [100.0, 0.0, 100.0],
        [-100.0, 0.0, 100.0],
    ];
    let uvs: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let png = encode_png_rgba([0, 255, 0, 255]);
    let mut bin = Vec::new();
    for p in positions {
        for f in p {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let uv_off = bin.len();
    for uv in uvs {
        for f in uv {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let idx_off = bin.len();
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let img_off = bin.len();
    bin.extend_from_slice(&png);
    let json = format!(
        r#"{{
            "asset": {{ "version": "2.0", "copyright": "Google" }},
            "extensions": {{ "CESIUM_RTC": {{ "center": [{}, {}, {}] }} }},
            "scene": 0,
            "scenes": [{{ "nodes": [0] }}],
            "nodes": [{{ "mesh": 0 }}],
            "meshes": [{{ "primitives": [{{ "attributes": {{ "POSITION": 0, "TEXCOORD_0": 1 }}, "indices": 2, "material": 0 }}] }}],
            "materials": [{{ "pbrMetallicRoughness": {{ "baseColorTexture": {{ "index": 0 }} }} }}],
            "textures": [{{ "source": 0 }}],
            "images": [{{ "bufferView": 3, "mimeType": "image/png" }}],
            "bufferViews": [
                {{ "buffer": 0, "byteOffset": 0, "byteLength": 48 }},
                {{ "buffer": 0, "byteOffset": {uv_off}, "byteLength": 32 }},
                {{ "buffer": 0, "byteOffset": {idx_off}, "byteLength": 12 }},
                {{ "buffer": 0, "byteOffset": {img_off}, "byteLength": {} }}
            ],
            "accessors": [
                {{ "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" }},
                {{ "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2" }},
                {{ "bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR" }}
            ]
        }}"#,
        tile_center.x,
        tile_center.y,
        tile_center.z,
        png.len()
    );
    build_glb(&json, &bin)
}

#[test]
fn headless_gpu_otw_draws_and_sensor_stays_isolated() {
    let Some(gpu) = crate::tests::gpu::try_host_gpu() else {
        return;
    };
    let runtime = SharedMapRuntime::new(
        gpu,
        CockpitDeviceTier::Desktop,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        None,
    )
    .unwrap();
    let style = truth_real_world_style(&SceneryEndpoints::catalog(14, 15)).unwrap();
    let asset = std::sync::Arc::new(UsdAircraftAsset::embedded_c172().unwrap());
    let mut truth = TruthSceneMap::new(
        &runtime,
        style,
        TruthSceneConfig {
            otw_size: [128, 128],
            stereo_otw: false,
            otw_depth_readout: false,
            sensor_size: [128, 128],
            request_overscan: 1.0,
        },
        asset,
    )
    .unwrap();

    let eye_geo = Geodetic::from_degrees(39.13, -75.47, 500.0);
    let eye_ecef = geodetic_to_ecef(&eye_geo);
    let local = LocalFrame::at(&eye_geo);
    let glb = build_green_quad_glb(eye_ecef + local.north() * 60.0 - local.up() * 20.0);
    truth.inject_google_3dtiles_test_glb(&glb);

    let vehicle = VehicleState::level_flight(&eye_geo, 0.0, 60.0);
    let mount = CameraMount::forward_nose(DVec3::ZERO);
    let frustum = symmetric_frustum(75.0_f64.to_radians(), 128, 128, 0.25, 300_000.0).unwrap();
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &mount,
        DVec3::ZERO,
        frustum,
        0.0,
    )
    .unwrap();
    truth
        .render_frame_slots(
            TruthSceneFrame {
                timestamp: Duration::from_millis(16),
                otw_stamp: Some(stamp),
                stereo_right_stamp: None,
                sensor_stamp: Some(stamp),
                extra_camera_slots: &[],
                entities: &[],
                aircraft: &[],
                ownship_camera_roles: &[],
                polar_runway: None,
            },
            TruthSlotMask::BOTH,
        )
        .unwrap();

    let otw_green = count_green_pixels(&truth.read_slot_rgba(truth.otw_slot()).unwrap());
    let sen_green = count_green_pixels(&truth.read_slot_rgba(truth.sensor_slot()).unwrap());
    assert!(
        otw_green > 100,
        "expected OTW slot to render injected green 3D tile, got {otw_green} green pixels"
    );
    assert_eq!(
        sen_green, 0,
        "sensor slot must stay isolated from Google 3D Tiles"
    );
}

fn count_green_pixels(buf: &[u8]) -> usize {
    buf.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[1] > px[0].saturating_add(30) && px[1] > px[2].saturating_add(30))
        .count()
}
