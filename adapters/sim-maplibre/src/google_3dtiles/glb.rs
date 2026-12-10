//! Pure-Rust GLB 2.0 + `KHR_draco_mesh_compression` + JPEG/PNG decoder for OGC 3D Tiles.

mod accessors;

use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DQuat, DVec3, Vec3};
use serde::Deserialize;
use sim_geo::{Geodetic, LocalFrame, ecef_to_geodetic};
use thiserror::Error;

use accessors::{
    compute_smooth_normals, decode_draco_primitive, decode_primitive_texture, decode_raw_primitive,
    read_u32_le, transform_normals,
};

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

/// OGC 3D Tiles glTF Y-up (`+X` right, `+Y` up, `+Z` out) to Z-up (`+X, -Z, +Y`) matrix.
fn gltf_y_up_to_z_up() -> DMat4 {
    DMat4::from_cols_array(&[
        1.0, 0.0, 0.0, 0.0, // X -> X
        0.0, 0.0, 1.0, 0.0, // Y -> Z
        0.0, -1.0, 0.0, 0.0, // Z -> -Y
        0.0, 0.0, 0.0, 1.0,
    ])
}

/// Vertex layout uploaded for every 3D tile primitive, relative to `anchor_ecef`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct TileVertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) uv: [f32; 2],
}

/// One RGBA8 mipmap level decoded off-thread for GPU upload.
#[derive(Clone, Debug)]
pub(crate) struct TextureMip {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

/// Decoded mesh primitive + mipmapped RGBA8 base-color texture and precomputed local frame.
#[derive(Clone, Debug)]
pub(crate) struct DecodedPrimitive {
    pub(crate) anchor_geo: Geodetic,
    pub(crate) ecef_to_tile_enu: DMat3,
    pub(crate) vertices: Vec<TileVertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) mips: Vec<TextureMip>,
}

/// Decoded contents of a single `.glb` tile payload.
#[derive(Clone, Debug)]
pub(crate) struct DecodedGlbTile {
    pub(crate) copyright: Option<String>,
    pub(crate) primitives: Vec<DecodedPrimitive>,
}

/// Failures while parsing or decoding a `.glb` payload.
#[derive(Debug, Error)]
pub(crate) enum GlbDecodeError {
    #[error("invalid GLB header or chunk framing")]
    InvalidContainer,
    #[error("GLB JSON parse failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Draco mesh decode failed: {0}")]
    Draco(String),
    #[error("missing or unsupported glTF buffer/accessor data")]
    InvalidGeometry,
    #[error("GLB texture decode failed: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfRoot {
    #[serde(default)]
    asset: Option<GltfAsset>,
    #[serde(default)]
    scene: Option<usize>,
    #[serde(default)]
    scenes: Vec<GltfScene>,
    #[serde(default)]
    nodes: Vec<GltfNode>,
    #[serde(default)]
    meshes: Vec<GltfMesh>,
    #[serde(default)]
    pub(super) materials: Vec<GltfMaterial>,
    #[serde(default)]
    pub(super) textures: Vec<GltfTexture>,
    #[serde(default)]
    pub(super) images: Vec<GltfImage>,
    #[serde(default)]
    pub(super) accessors: Vec<GltfAccessor>,
    #[serde(rename = "bufferViews", default)]
    pub(super) buffer_views: Vec<GltfBufferView>,
    #[serde(default)]
    extensions: Option<GltfRootExtensions>,
}

#[derive(Debug, Deserialize)]
struct GltfAsset {
    #[serde(default)]
    copyright: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GltfRootExtensions {
    #[serde(rename = "CESIUM_RTC", default)]
    cesium_rtc: Option<CesiumRtc>,
}

#[derive(Debug, Deserialize)]
struct CesiumRtc {
    center: [f64; 3],
}

#[derive(Debug, Deserialize)]
struct GltfScene {
    #[serde(default)]
    nodes: Vec<usize>,
}

#[derive(Debug, Deserialize)]
struct GltfNode {
    #[serde(default)]
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    #[serde(default)]
    matrix: Option<[f64; 16]>,
    #[serde(default)]
    translation: Option<[f64; 3]>,
    #[serde(default)]
    rotation: Option<[f64; 4]>,
    #[serde(default)]
    scale: Option<[f64; 3]>,
}

#[derive(Debug, Deserialize)]
struct GltfMesh {
    #[serde(default)]
    primitives: Vec<GltfPrimitive>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfPrimitive {
    #[serde(default)]
    pub(super) attributes: BTreeMap<String, usize>,
    #[serde(default)]
    pub(super) indices: Option<usize>,
    #[serde(default)]
    material: Option<usize>,
    #[serde(default)]
    mode: Option<u32>,
    #[serde(default)]
    extensions: Option<GltfPrimitiveExtensions>,
}

#[derive(Debug, Deserialize)]
struct GltfPrimitiveExtensions {
    #[serde(rename = "KHR_draco_mesh_compression", default)]
    draco: Option<DracoPrimitiveExt>,
}

#[derive(Debug, Deserialize)]
pub(super) struct DracoPrimitiveExt {
    #[serde(rename = "bufferView")]
    pub(super) buffer_view: usize,
    #[serde(default)]
    pub(super) attributes: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfMaterial {
    #[serde(rename = "pbrMetallicRoughness", default)]
    pub(super) pbr: Option<GltfPbr>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfPbr {
    #[serde(rename = "baseColorTexture", default)]
    pub(super) base_color_texture: Option<GltfTextureInfo>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfTextureInfo {
    pub(super) index: usize,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfTexture {
    #[serde(default)]
    pub(super) source: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfImage {
    #[serde(rename = "bufferView", default)]
    pub(super) buffer_view: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfAccessor {
    #[serde(rename = "bufferView", default)]
    pub(super) buffer_view: Option<usize>,
    #[serde(rename = "byteOffset", default)]
    pub(super) byte_offset: usize,
    #[serde(rename = "componentType")]
    pub(super) component_type: u32,
    pub(super) count: usize,
    #[serde(rename = "type")]
    pub(super) kind: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct GltfBufferView {
    #[serde(rename = "byteOffset", default)]
    pub(super) byte_offset: usize,
    #[serde(rename = "byteLength")]
    pub(super) byte_length: usize,
    #[serde(rename = "byteStride", default)]
    pub(super) byte_stride: Option<usize>,
}

/// Decodes a binary `.glb` payload and transforms vertex coordinates into WGS84 ECEF.
pub(crate) fn decode_glb_tile(
    bytes: &[u8],
    tile_transform: DMat4,
) -> Result<DecodedGlbTile, GlbDecodeError> {
    let (json_bytes, bin_bytes) = split_glb_chunks(bytes)?;
    let root: GltfRoot = serde_json::from_slice(json_bytes)?;
    let copyright = root.asset.as_ref().and_then(|a| a.copyright.clone());
    let rtc_offset = root
        .extensions
        .as_ref()
        .and_then(|e| e.cesium_rtc.as_ref())
        .map_or(DVec3::ZERO, |rtc| DVec3::from_array(rtc.center));
    let rtc_mat = DMat4::from_translation(rtc_offset);

    let mut mesh_draws = Vec::new();
    collect_scene_meshes(&root, &mut mesh_draws);

    let mut primitives = Vec::new();
    for (mesh_idx, node_world) in mesh_draws {
        let Some(mesh) = root.meshes.get(mesh_idx) else {
            continue;
        };
        let ecef_from_local = tile_transform * rtc_mat * gltf_y_up_to_z_up() * node_world;
        for prim in &mesh.primitives {
            if prim.mode.unwrap_or(4) != 4 {
                continue;
            }
            if let Some(decoded) = decode_primitive(&root, bin_bytes, prim, ecef_from_local)? {
                primitives.push(decoded);
            }
        }
    }
    Ok(DecodedGlbTile {
        copyright,
        primitives,
    })
}

fn split_glb_chunks(bytes: &[u8]) -> Result<(&[u8], &[u8]), GlbDecodeError> {
    let header = bytes.get(..12).ok_or(GlbDecodeError::InvalidContainer)?;
    let magic = read_u32_le(header.get(..4))?;
    let version = read_u32_le(header.get(4..8))?;
    let total_len = usize::try_from(read_u32_le(header.get(8..12))?)
        .map_err(|_| GlbDecodeError::InvalidContainer)?;
    if magic != GLB_MAGIC || version != GLB_VERSION || total_len > bytes.len() {
        return Err(GlbDecodeError::InvalidContainer);
    }

    let mut offset = 12_usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: &[u8] = &[];
    while offset.saturating_add(8) <= total_len {
        let chunk_hdr = bytes
            .get(offset..offset.saturating_add(8))
            .ok_or(GlbDecodeError::InvalidContainer)?;
        let len = usize::try_from(read_u32_le(chunk_hdr.get(..4))?)
            .map_err(|_| GlbDecodeError::InvalidContainer)?;
        let kind = read_u32_le(chunk_hdr.get(4..8))?;
        let data_start = offset.saturating_add(8);
        let data_end = data_start
            .checked_add(len)
            .ok_or(GlbDecodeError::InvalidContainer)?;
        let data = bytes
            .get(data_start..data_end)
            .ok_or(GlbDecodeError::InvalidContainer)?;
        if kind == CHUNK_JSON && json_chunk.is_none() {
            json_chunk = Some(data);
        } else if kind == CHUNK_BIN && bin_chunk.is_empty() {
            bin_chunk = data;
        }
        offset = data_end;
    }
    let json = json_chunk.ok_or(GlbDecodeError::InvalidContainer)?;
    Ok((json, bin_chunk))
}

fn collect_scene_meshes(root: &GltfRoot, out: &mut Vec<(usize, DMat4)>) {
    if root.scenes.is_empty() {
        for (idx, node) in root.nodes.iter().enumerate() {
            if let Some(mesh_idx) = node.mesh {
                let _ = idx;
                out.push((mesh_idx, node_local_matrix(node)));
            }
        }
        return;
    }
    let scene_idx = root.scene.unwrap_or(0);
    let Some(scene) = root.scenes.get(scene_idx) else {
        return;
    };
    let mut stack: Vec<(usize, DMat4)> = scene
        .nodes
        .iter()
        .rev()
        .map(|&n| (n, DMat4::IDENTITY))
        .collect();
    let mut visited = 0_usize;
    while let Some((node_idx, parent_mat)) = stack.pop() {
        visited = visited.wrapping_add(1);
        if visited > root.nodes.len().saturating_mul(4).max(64) {
            break;
        }
        let Some(node) = root.nodes.get(node_idx) else {
            continue;
        };
        let world = parent_mat * node_local_matrix(node);
        if let Some(mesh_idx) = node.mesh {
            out.push((mesh_idx, world));
        }
        for &child in node.children.iter().rev() {
            stack.push((child, world));
        }
    }
}

fn node_local_matrix(node: &GltfNode) -> DMat4 {
    if let Some(cols) = node.matrix {
        return DMat4::from_cols_array(&cols);
    }
    let t = node.translation.map_or(DVec3::ZERO, DVec3::from_array);
    let r = node
        .rotation
        .map_or(DQuat::IDENTITY, |[x, y, z, w]| DQuat::from_xyzw(x, y, z, w));
    let s = node.scale.map_or(DVec3::ONE, DVec3::from_array);
    DMat4::from_scale_rotation_translation(s, r, t)
}

fn decode_primitive(
    root: &GltfRoot,
    bin: &[u8],
    prim: &GltfPrimitive,
    ecef_from_local: DMat4,
) -> Result<Option<DecodedPrimitive>, GlbDecodeError> {
    let raw = if let Some(draco) = prim.extensions.as_ref().and_then(|e| e.draco.as_ref()) {
        decode_draco_primitive(root, bin, draco)?
    } else {
        decode_raw_primitive(root, bin, prim)?
    };
    if raw.positions.is_empty() || raw.indices.is_empty() {
        return Ok(None);
    }

    let mut sum = DVec3::ZERO;
    let mut ecef_positions = Vec::with_capacity(raw.positions.len());
    for pos in &raw.positions {
        let world = ecef_from_local.transform_point3(pos.as_dvec3());
        sum += world;
        ecef_positions.push(world);
    }
    let anchor_ecef = sum / (ecef_positions.len() as f64);

    let mut normals = transform_normals(&raw.normals, ecef_from_local);
    if normals.len() != ecef_positions.len() {
        normals = compute_smooth_normals(&ecef_positions, &raw.indices);
    }

    let mut vertices = Vec::with_capacity(ecef_positions.len());
    for (idx, pos_ecef) in ecef_positions.iter().enumerate() {
        let rel = (*pos_ecef - anchor_ecef).as_vec3();
        let normal = normals.get(idx).copied().unwrap_or(Vec3::Z);
        let uv = raw.uvs.get(idx).copied().unwrap_or([0.0, 0.0]);
        vertices.push(TileVertex {
            position: rel.to_array(),
            normal: normal.to_array(),
            uv,
        });
    }

    let mips = decode_primitive_texture(root, bin, prim.material)?;
    let anchor_geo = ecef_to_geodetic(anchor_ecef);
    let ecef_to_tile_enu = LocalFrame::at(&anchor_geo).enu_to_ecef().transpose();
    Ok(Some(DecodedPrimitive {
        anchor_geo,
        ecef_to_tile_enu,
        vertices,
        indices: raw.indices,
        mips,
    }))
}
