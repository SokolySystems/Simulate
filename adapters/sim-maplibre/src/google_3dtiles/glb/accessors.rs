//! glTF primitive, Draco compression, accessor, and base-color texture decoding helpers.

use draco_core::{
    decoder_buffer::DecoderBuffer, geometry_attribute::GeometryAttributeType, mesh::Mesh,
    mesh_decoder::MeshDecoder,
};
use glam::{DMat4, DVec3, Vec3};

use super::{DracoPrimitiveExt, GlbDecodeError, GltfPrimitive, GltfRoot, TextureMip};

pub(super) struct RawGeometry {
    pub(super) positions: Vec<Vec3>,
    pub(super) normals: Vec<Vec3>,
    pub(super) uvs: Vec<[f32; 2]>,
    pub(super) indices: Vec<u32>,
}

pub(super) fn decode_draco_primitive(
    root: &GltfRoot,
    bin: &[u8],
    draco: &DracoPrimitiveExt,
) -> Result<RawGeometry, GlbDecodeError> {
    let payload = buffer_view_slice(root, bin, draco.buffer_view)?;
    let mut buf = DecoderBuffer::new(payload);
    let mut mesh = Mesh::new();
    MeshDecoder::new()
        .decode(&mut buf, &mut mesh)
        .map_err(|err| GlbDecodeError::Draco(err.to_string()))?;

    let num_points = mesh.num_points();
    let pos_att = draco
        .attributes
        .get("POSITION")
        .and_then(|&uid| mesh.attribute_by_unique_id(uid))
        .or_else(|| find_attribute_by_type(&mesh, GeometryAttributeType::Position))
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    let pos_f32 = pos_att.read_f32s(num_points, 3);
    let positions: Vec<Vec3> = pos_f32
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[x, y, z]| Vec3::new(x, y, z))
        .collect();

    let normals = draco
        .attributes
        .get("NORMAL")
        .and_then(|&uid| mesh.attribute_by_unique_id(uid))
        .or_else(|| find_attribute_by_type(&mesh, GeometryAttributeType::Normal))
        .map(|att| {
            att.read_f32s(num_points, 3)
                .as_chunks::<3>()
                .0
                .iter()
                .map(|&[x, y, z]| Vec3::new(x, y, z))
                .collect()
        })
        .unwrap_or_default();

    let uvs = draco
        .attributes
        .get("TEXCOORD_0")
        .and_then(|&uid| mesh.attribute_by_unique_id(uid))
        .or_else(|| find_attribute_by_type(&mesh, GeometryAttributeType::TexCoord))
        .map(|att| att.read_f32s(num_points, 2).as_chunks::<2>().0.to_vec())
        .unwrap_or_default();

    let mut indices = Vec::with_capacity(mesh.num_faces().saturating_mul(3));
    for &[a, b, c] in mesh.faces() {
        indices.push(a.0);
        indices.push(b.0);
        indices.push(c.0);
    }

    Ok(RawGeometry {
        positions,
        normals,
        uvs,
        indices,
    })
}

fn find_attribute_by_type(
    mesh: &Mesh,
    kind: GeometryAttributeType,
) -> Option<&draco_core::geometry_attribute::PointAttribute> {
    let count = mesh.num_attributes();
    for id in 0..count {
        if let Ok(att) = mesh.try_attribute(id)
            && att.attribute_type() == kind
        {
            return Some(att);
        }
    }
    None
}

pub(super) fn decode_raw_primitive(
    root: &GltfRoot,
    bin: &[u8],
    prim: &GltfPrimitive,
) -> Result<RawGeometry, GlbDecodeError> {
    let pos_idx = *prim
        .attributes
        .get("POSITION")
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    let positions = read_vec3_accessor(root, bin, pos_idx)?;
    let normals = match prim.attributes.get("NORMAL") {
        Some(&idx) => read_vec3_accessor(root, bin, idx)?,
        None => Vec::new(),
    };
    let uvs = match prim.attributes.get("TEXCOORD_0") {
        Some(&idx) => read_vec2_accessor(root, bin, idx)?,
        None => Vec::new(),
    };
    let indices = match prim.indices {
        Some(idx) => read_indices_accessor(root, bin, idx)?,
        None => (0..u32::try_from(positions.len()).unwrap_or(0)).collect(),
    };
    Ok(RawGeometry {
        positions,
        normals,
        uvs,
        indices,
    })
}

fn buffer_view_slice<'a>(
    root: &GltfRoot,
    bin: &'a [u8],
    view_idx: usize,
) -> Result<&'a [u8], GlbDecodeError> {
    let view = root
        .buffer_views
        .get(view_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    let end = view
        .byte_offset
        .checked_add(view.byte_length)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    bin.get(view.byte_offset..end)
        .ok_or(GlbDecodeError::InvalidGeometry)
}

fn accessor_slice<'a>(
    root: &GltfRoot,
    bin: &'a [u8],
    accessor_idx: usize,
    element_bytes: usize,
) -> Result<(&'a [u8], usize, usize), GlbDecodeError> {
    let acc = root
        .accessors
        .get(accessor_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    let view_idx = acc.buffer_view.ok_or(GlbDecodeError::InvalidGeometry)?;
    let view = root
        .buffer_views
        .get(view_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    let stride = view.byte_stride.unwrap_or(element_bytes);
    if stride < element_bytes {
        return Err(GlbDecodeError::InvalidGeometry);
    }
    let slice = buffer_view_slice(root, bin, view_idx)?;
    let rest = slice
        .get(acc.byte_offset..)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    Ok((rest, stride, acc.count))
}

fn read_vec3_accessor(
    root: &GltfRoot,
    bin: &[u8],
    accessor_idx: usize,
) -> Result<Vec<Vec3>, GlbDecodeError> {
    let acc = root
        .accessors
        .get(accessor_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    if acc.component_type != 5126 || acc.kind != "VEC3" {
        return Err(GlbDecodeError::InvalidGeometry);
    }
    let (data, stride, count) = accessor_slice(root, bin, accessor_idx, 12)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i.saturating_mul(stride);
        let x = read_f32_le(data.get(base..base.saturating_add(4)))?;
        let y = read_f32_le(data.get(base.saturating_add(4)..base.saturating_add(8)))?;
        let z = read_f32_le(data.get(base.saturating_add(8)..base.saturating_add(12)))?;
        out.push(Vec3::new(x, y, z));
    }
    Ok(out)
}

fn read_vec2_accessor(
    root: &GltfRoot,
    bin: &[u8],
    accessor_idx: usize,
) -> Result<Vec<[f32; 2]>, GlbDecodeError> {
    let acc = root
        .accessors
        .get(accessor_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    if acc.component_type != 5126 || acc.kind != "VEC2" {
        return Err(GlbDecodeError::InvalidGeometry);
    }
    let (data, stride, count) = accessor_slice(root, bin, accessor_idx, 8)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i.saturating_mul(stride);
        let u = read_f32_le(data.get(base..base.saturating_add(4)))?;
        let v = read_f32_le(data.get(base.saturating_add(4)..base.saturating_add(8)))?;
        out.push([u, v]);
    }
    Ok(out)
}

fn read_indices_accessor(
    root: &GltfRoot,
    bin: &[u8],
    accessor_idx: usize,
) -> Result<Vec<u32>, GlbDecodeError> {
    let acc = root
        .accessors
        .get(accessor_idx)
        .ok_or(GlbDecodeError::InvalidGeometry)?;
    if acc.kind != "SCALAR" {
        return Err(GlbDecodeError::InvalidGeometry);
    }
    let width = match acc.component_type {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        _ => return Err(GlbDecodeError::InvalidGeometry),
    };
    let (data, stride, count) = accessor_slice(root, bin, accessor_idx, width)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i.saturating_mul(stride);
        let val = match acc.component_type {
            5121 => u32::from(*data.get(base).ok_or(GlbDecodeError::InvalidGeometry)?),
            5123 => {
                let bytes: [u8; 2] = data
                    .get(base..base.saturating_add(2))
                    .and_then(|s| s.try_into().ok())
                    .ok_or(GlbDecodeError::InvalidGeometry)?;
                u32::from(u16::from_le_bytes(bytes))
            }
            5125 => read_u32_le(data.get(base..base.saturating_add(4)))?,
            _ => return Err(GlbDecodeError::InvalidGeometry),
        };
        out.push(val);
    }
    Ok(out)
}

pub(super) fn read_u32_le(slice: Option<&[u8]>) -> Result<u32, GlbDecodeError> {
    let bytes = slice.ok_or(GlbDecodeError::InvalidContainer)?;
    let arr: [u8; 4] = bytes
        .try_into()
        .map_err(|_| GlbDecodeError::InvalidContainer)?;
    Ok(u32::from_le_bytes(arr))
}

fn read_f32_le(slice: Option<&[u8]>) -> Result<f32, GlbDecodeError> {
    let bytes = slice.ok_or(GlbDecodeError::InvalidGeometry)?;
    let arr: [u8; 4] = bytes
        .try_into()
        .map_err(|_| GlbDecodeError::InvalidGeometry)?;
    Ok(f32::from_le_bytes(arr))
}

pub(super) fn transform_normals(normals: &[Vec3], mat: DMat4) -> Vec<Vec3> {
    let rot = glam::DMat3::from_mat4(mat);
    normals
        .iter()
        .map(|n| {
            let v = rot * n.as_dvec3();
            v.try_normalize().unwrap_or(DVec3::Z).as_vec3()
        })
        .collect()
}

pub(super) fn compute_smooth_normals(positions: &[DVec3], indices: &[u32]) -> Vec<Vec3> {
    let mut accum = vec![DVec3::ZERO; positions.len()];
    for &[ia, ib, ic] in indices.as_chunks::<3>().0 {
        let (Some(&pa), Some(&pb), Some(&pc)) = (
            positions.get(ia as usize),
            positions.get(ib as usize),
            positions.get(ic as usize),
        ) else {
            continue;
        };
        let face_n = (pb - pa).cross(pc - pa);
        for &idx in &[ia, ib, ic] {
            if let Some(slot) = accum.get_mut(idx as usize) {
                *slot += face_n;
            }
        }
    }
    accum
        .into_iter()
        .map(|n| n.try_normalize().unwrap_or(DVec3::Z).as_vec3())
        .collect()
}

pub(super) fn decode_primitive_texture(
    root: &GltfRoot,
    bin: &[u8],
    material_idx: Option<usize>,
) -> Result<Vec<TextureMip>, GlbDecodeError> {
    let img_bytes = material_idx
        .and_then(|m| root.materials.get(m))
        .and_then(|m| m.pbr.as_ref())
        .and_then(|p| p.base_color_texture.as_ref())
        .and_then(|t| root.textures.get(t.index))
        .and_then(|t| t.source)
        .and_then(|s| root.images.get(s))
        .and_then(|i| i.buffer_view)
        .and_then(|bv| buffer_view_slice(root, bin, bv).ok());
    let Some(bytes) = img_bytes else {
        return Ok(vec![TextureMip {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        }]);
    };
    let rgba = image::load_from_memory(bytes)?.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(build_mip_chain(w.max(1), h.max(1), rgba.into_raw()))
}

fn build_mip_chain(width: u32, height: u32, base_rgba: Vec<u8>) -> Vec<TextureMip> {
    const MAX_MIPS: usize = 6;
    let mut mips = Vec::with_capacity(MAX_MIPS);
    mips.push(TextureMip {
        width,
        height,
        rgba: base_rgba,
    });
    while mips.len() < MAX_MIPS {
        let Some(prev) = mips.last() else {
            break;
        };
        if prev.width <= 1 && prev.height <= 1 {
            break;
        }
        mips.push(downsample_mip(prev));
    }
    mips
}

fn downsample_mip(src: &TextureMip) -> TextureMip {
    let dst_w = (src.width / 2).max(1);
    let dst_h = (src.height / 2).max(1);
    let src_w = src.width as usize;
    let src_h = src.height as usize;
    let mut out = vec![0_u8; (dst_w as usize) * (dst_h as usize) * 4];
    for y in 0..dst_h as usize {
        let sy0 = (y * 2).min(src_h.saturating_sub(1));
        let sy1 = (y * 2 + 1).min(src_h.saturating_sub(1));
        for x in 0..dst_w as usize {
            let sx0 = (x * 2).min(src_w.saturating_sub(1));
            let sx1 = (x * 2 + 1).min(src_w.saturating_sub(1));
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
            let dst_base = (y * (dst_w as usize) + x) * 4;
            for c in 0..4 {
                let mut sum = 0_u32;
                for &(sx, sy) in &coords {
                    let sidx = (sy * src_w + sx) * 4 + c;
                    sum += u32::from(src.rgba.get(sidx).copied().unwrap_or(255));
                }
                if let Some(slot) = out.get_mut(dst_base + c) {
                    *slot = (sum >> 2) as u8;
                }
            }
        }
    }
    TextureMip {
        width: dst_w,
        height: dst_h,
        rgba: out,
    }
}
