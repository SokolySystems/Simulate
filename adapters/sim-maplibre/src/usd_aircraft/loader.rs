//! OpenUSD stage composition and `UsdGeomMesh` + `UsdPreviewSurface` extraction.

use glam::{DMat4, DVec3};
use openusd::{
    gf, sdf,
    tf::Token,
    usd::{Prim, PrimPredicate, SchemaBase, Stage},
};
use openusd_schemas::{
    geom::{self, GprimSchema, MeshSchema, PointBasedSchema, XformCache},
    shade,
};

use super::{
    DisplayAtlas, EmbeddedUsdResolver, PartRole, PbrMaterial, Relief, SurfaceDetail,
    UsdAircraftAsset, UsdMeshPart, UsdMeshVertex,
};
use crate::MapAdapterError;

mod cockpit;
mod implicit;

fn mesh_paths(stage: &Stage) -> Result<Vec<sdf::Path>, MapAdapterError> {
    let mut mesh_paths: Vec<sdf::Path> = Vec::new();
    stage
        .traverse(PrimPredicate::DEFAULT_PROXIES, |path| {
            mesh_paths.push(path.clone());
        })
        .map_err(|err| MapAdapterError::OpenUsd {
            detail: err.to_string(),
        })?;

    Ok(mesh_paths)
}

/// Composes the stage rooted at `identifier`; `baked_occlusion` stands in for the bake
/// when the stage has one made ahead of time.
pub(super) fn load_aircraft(
    identifier: &str,
    resolver: EmbeddedUsdResolver,
    baked_occlusion: Option<&[u8]>,
    instruments: Option<&sim_pack::InstrumentPackDocument>,
) -> Result<UsdAircraftAsset, MapAdapterError> {
    load_aircraft_with_donor(identifier, resolver, baked_occlusion, None, instruments)
}

/// Like [`load_aircraft`], reusing baked occlusion from matching parts of `donor` when
/// no dedicated table is supplied so livery switches avoid re-baking the full airframe.
pub(super) fn load_aircraft_with_donor(
    identifier: &str,
    resolver: EmbeddedUsdResolver,
    baked_occlusion: Option<&[u8]>,
    donor: Option<&UsdAircraftAsset>,
    instruments: Option<&sim_pack::InstrumentPackDocument>,
) -> Result<UsdAircraftAsset, MapAdapterError> {
    let stage = Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .resolver(resolver)
        .open(identifier)
        .map_err(|err| MapAdapterError::OpenUsd {
            detail: err.to_string(),
        })?;

    let mesh_paths = mesh_paths(&stage)?;
    let mut xform_cache = XformCache::default();
    let mut parts = Vec::new();
    let mut plates = Vec::new();
    let (mut mounts, mut screens) = (Vec::new(), Vec::new());
    for path in mesh_paths {
        if let Some(mut part) = decode_mesh_prim(&stage, &mut xform_cache, &path)? {
            if part.role == PartRole::DisplaySurface
                && let Ok(prim) = stage.prim(path)
            {
                if let Ok(Some(size)) = prim.attribute("sim:liveScreen").get::<gf::Vec2i>() {
                    let size = [size.x, size.y].map(|side| u32::try_from(side).unwrap_or(0));
                    screens.push((parts.len(), size));
                } else if let Ok(Some(label)) = prim.attribute("sim:placard").get::<String>() {
                    plates.push(super::dials::Inscription {
                        path: part.prim_path.clone(),
                        text: label,
                        ink_edges: prim
                            .attribute("sim:inkEdges")
                            .get::<Vec<gf::Vec2f>>()
                            .ok()
                            .flatten()
                            .into_iter()
                            .flatten()
                            .map(|p| [p.x, p.y])
                            .collect(),
                        stencil_srgb: None,
                    });
                } else if instruments.is_some()
                    && let Ok(Some(profile)) =
                        prim.attribute("sim:instrumentProfile").get::<Token>()
                {
                    let source = prim.attribute("sim:receiver").get::<Token>().ok().flatten();
                    let input = source.as_ref().map(Token::as_str);
                    if profile.as_str() == "nav-radio" {
                        part.role = PartRole::NavReadout(super::dials::Mount::window(input)?);
                    } else {
                        mounts.push(super::dials::Mount::new(
                            parts.len(),
                            profile.as_str(),
                            input,
                        )?);
                    }
                }
            }
            parts.push(part);
        }
    }
    if parts.is_empty() {
        return Err(MapAdapterError::OpenUsd {
            detail: format!("OpenUSD stage '{identifier}' contained zero UsdGeomMesh prims"),
        });
    }
    let (atlas, live_screens) = attach_faces(&mut parts, instruments, plates, &mounts, &screens)?;
    if root_flag(&stage, "sim:shareLightProbes") {
        for part in &mut parts {
            part.detail.share_light_probes = true;
        }
    }
    let mut aircraft = finalize_aircraft(identifier, parts, baked_occlusion, donor);
    aircraft.display_atlas = atlas.map(std::sync::Arc::new);
    aircraft.live_screens = live_screens;
    aircraft.enclosed_cabin = root_flag(&stage, "sim:enclosedCabin");
    Ok(aircraft)
}

/// Whether the model's root prim sets the flag `key`.
fn root_flag(stage: &Stage, key: &str) -> bool {
    stage
        .default_prim()
        .and_then(|name| stage.prim(format!("/{name}")).ok())
        .and_then(|prim| prim.attribute(key).get::<bool>().ok().flatten())
        .unwrap_or(false)
}

/// Gives display surfaces their picture: dials and placards from an instrument pack, or live
/// screens without one.
fn attach_faces(
    parts: &mut Vec<UsdMeshPart>,
    instruments: Option<&sim_pack::InstrumentPackDocument>,
    plates: Vec<super::dials::Inscription>,
    mounts: &[super::dials::Mount],
    screens: &[(usize, [u32; 2])],
) -> Result<(Option<DisplayAtlas>, super::dials::LiveScreens), MapAdapterError> {
    let refused = |detail: &str| MapAdapterError::OpenUsd {
        detail: detail.to_owned(),
    };
    let Some(pack) = instruments else {
        let attached = super::dials::attach_screens(parts, screens)?;
        return Ok(attached.map_or_else(Default::default, |(atlas, named)| (Some(atlas), named)));
    };
    if !screens.is_empty() {
        return Err(refused(
            "live screens cannot share a panel with an instrument pack",
        ));
    }
    let atlas = super::dials::attach_pack(parts, pack, plates, Default::default(), mounts);
    if atlas.is_none() && !mounts.is_empty() {
        return Err(refused("could not assemble instrument plates"));
    }
    Ok((atlas, Default::default()))
}

fn finalize_aircraft(
    identifier: &str,
    mut parts: Vec<UsdMeshPart>,
    baked_occlusion: Option<&[u8]>,
    donor: Option<&UsdAircraftAsset>,
) -> UsdAircraftAsset {
    if let Some(donor) = donor
        && baked_occlusion.is_none()
        && super::occlusion::reuse_baked_by_path(&mut parts, donor)
    {
        UsdAircraftAsset::from_parts(parts)
    } else {
        UsdAircraftAsset::airframe_with_occlusion(identifier, parts, baked_occlusion)
    }
}

fn decode_mesh_prim(
    stage: &Stage,
    xform_cache: &mut XformCache,
    path: &sdf::Path,
) -> Result<Option<UsdMeshPart>, MapAdapterError> {
    let Some((prim, (mut vertices, indices), double_sided)) = part_geometry(stage, path)? else {
        return Ok(None);
    };
    let prim = &prim;
    let gf_mat = xform_cache
        .local_to_world_transform(prim)
        .map_err(schema_err)?;
    let mut rest_to_aircraft = DMat4::from_cols_array(&gf_mat.0);
    implicit::bake_scale(&mut rest_to_aircraft, &mut vertices);

    let role_tok = prim
        .attribute("sim:partRole")
        .get::<Token>()
        .ok()
        .flatten()
        .map_or_else(String::new, |t| t.as_str().to_owned());
    let mut role = PartRole::from_token(&role_tok);
    let custom_hinge_axis = resolve_hinge_axis(stage, path);
    let needle_channel = prim
        .attribute("sim:needleChannel")
        .get::<i32>()
        .ok()
        .flatten()
        .and_then(|ch| usize::try_from(ch).ok());
    let material = resolve_material(stage, path, prim)?;
    if role == PartRole::CabinExterior && material.opacity < 0.99 {
        role = PartRole::CabinGlass;
    }
    Ok(Some(UsdMeshPart {
        prim_path: path.to_string(),
        role,
        material,
        double_sided,
        rest_to_aircraft,
        custom_hinge_axis,
        needle_channel,
        control_joints: cockpit::joints(prim, role)?,
        detail: surface_detail(prim)?,
        surface: crate::usd_aircraft::PartSurface::Material,
        vertices,
        indices,
    }))
}

/// The relief a mesh asks for with `sim:relief`, and the pitch of it or of a plain grain.
fn surface_detail(prim: &Prim) -> Result<SurfaceDetail, MapAdapterError> {
    let name = prim.attribute("sim:relief").get::<Token>().ok().flatten();
    let relief = name.map_or(Ok(Relief::Plain), |name| {
        Relief::from_token(name.as_str()).ok_or_else(|| MapAdapterError::OpenUsd {
            detail: format!("unknown sim:relief {name} on {}", prim.path()),
        })
    })?;
    let grain_pitch_m = prim
        .attribute("sim:grainPitchM")
        .get::<f32>()
        .ok()
        .flatten()
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or_default();
    Ok(SurfaceDetail {
        omit_occlusion: prim
            .attribute("sim:omitOcclusion")
            .get::<bool>()
            .ok()
            .flatten()
            .unwrap_or(false),
        relief,
        grain_pitch_m,
        omit_cabin_light: prim
            .attribute("sim:omitCabinLight")
            .get::<bool>()
            .ok()
            .flatten()
            .unwrap_or_default(),
        ..Default::default()
    })
}

/// Triangles of a `Mesh` or of an implicit gprim (`Cube`, `Sphere`, `Cylinder`, `Cone`,
/// `Capsule`), with the prim and its `doubleSided`; `None` for other prims or no triangles.
fn part_geometry(stage: &Stage, path: &sdf::Path) -> Result<Option<Decoded>, MapAdapterError> {
    if let Some(mesh) = geom::Mesh::get(stage, path.clone()).map_err(usd_err)? {
        let prim = mesh.prim().clone();
        let points = mesh.points().map_err(usd_err)?.unwrap_or_default();
        let normals = mesh.normals().map_err(usd_err)?.unwrap_or_default();
        let counts = mesh
            .face_vertex_counts()
            .map_err(usd_err)?
            .unwrap_or_default();
        let raw_indices = mesh
            .face_vertex_indices()
            .map_err(usd_err)?
            .unwrap_or_default();
        let uvs = prim
            .attribute("primvars:st")
            .get::<Vec<gf::Vec2f>>()
            .ok()
            .flatten()
            .unwrap_or_default();
        let double_sided = mesh.double_sided().map_err(usd_err)?.unwrap_or(false);
        let buffers = triangulate_usd_mesh(&points, &normals, &uvs, &counts, &raw_indices);
        return Ok((!buffers.1.is_empty()).then_some((prim, buffers, double_sided)));
    }
    let Ok(prim) = stage.prim(path.clone()) else {
        return Ok(None);
    };
    let Some(buffers) = implicit::geometry(&prim) else {
        return Ok(None);
    };
    let double_sided = prim
        .attribute("doubleSided")
        .get::<bool>()
        .ok()
        .flatten()
        .unwrap_or(false);
    Ok(Some((prim, buffers, double_sided)))
}

/// A decoded gprim: the prim, its vertex and index buffers, and `doubleSided`.
type Decoded = (openusd::usd::Prim, (Vec<UsdMeshVertex>, Vec<u32>), bool);

fn resolve_hinge_axis(stage: &Stage, path: &sdf::Path) -> Option<DVec3> {
    for anc in path.ancestors_below_root() {
        let Ok(prim) = stage.prim(anc) else {
            continue;
        };
        if let Ok(Some(v)) = prim.attribute("sim:hingeAxis").get::<gf::Vec3d>() {
            return Some(DVec3::new(v.x, v.y, v.z));
        }
    }
    None
}

fn resolve_material(
    stage: &Stage,
    path: &sdf::Path,
    prim: &openusd::usd::Prim,
) -> Result<PbrMaterial, MapAdapterError> {
    let Some(mat_path) = find_bound_material_path(stage, path, prim) else {
        return Ok(PbrMaterial::default());
    };
    if let Ok(Some(surface)) = shade::read_preview_surface(stage, &mat_path) {
        let mut mat = PbrMaterial::default();
        if let Some(c) = surface.diffuse_color.value() {
            mat.diffuse_rgb = [c.x, c.y, c.z];
        }
        if let Some(e) = surface.emissive_color.value() {
            mat.emissive_rgb = [e.x, e.y, e.z];
        }
        if let Some(&m) = surface.metallic.value() {
            mat.metallic = m.clamp(0.0, 1.0);
        }
        if let Some(&r) = surface.roughness.value() {
            mat.roughness = r.clamp(0.04, 1.0);
        }
        if let Some(&o) = surface.opacity.value() {
            mat.opacity = o.clamp(0.0, 1.0);
        }
        if mat.opacity >= 0.99
            && (mat_path.to_string().ends_with("/Glass")
                || path.to_string().ends_with("/Window/Glass"))
        {
            mat.opacity = 0.32;
        }
        return Ok(mat);
    }
    let mut mat = read_fallback_pbr_shader(stage, &mat_path)?;
    if mat.opacity >= 0.99
        && (mat_path.to_string().ends_with("/Glass") || path.to_string().ends_with("/Window/Glass"))
    {
        mat.opacity = 0.32;
    }
    Ok(mat)
}

fn find_bound_material_path(
    stage: &Stage,
    path: &sdf::Path,
    prim: &openusd::usd::Prim,
) -> Option<sdf::Path> {
    if let Some(p) = direct_or_rel_material(prim) {
        return Some(p);
    }
    let ancestors: Vec<sdf::Path> = path.ancestors_below_root().collect();
    for anc in ancestors.into_iter().rev() {
        if let Ok(anc_prim) = stage.prim(anc)
            && let Some(p) = direct_or_rel_material(&anc_prim)
        {
            return Some(p);
        }
    }
    None
}

fn direct_or_rel_material(prim: &openusd::usd::Prim) -> Option<sdf::Path> {
    let binding = shade::MaterialBindingAPI::from_prim_unchecked(prim.clone());
    if let Ok(Some(p)) = binding.direct_binding(shade::tokens::ALL_PURPOSE) {
        return Some(p);
    }
    if let Ok(targets) = prim.relationship("material:binding").targets()
        && let Some(first) = targets.first()
    {
        return Some(first.clone());
    }
    None
}

fn read_fallback_pbr_shader(
    stage: &Stage,
    mat_path: &sdf::Path,
) -> Result<PbrMaterial, MapAdapterError> {
    let mut mat = PbrMaterial::default();
    let Ok(shader_path) = mat_path.append_path("PbrShader") else {
        return Ok(mat);
    };
    let Ok(shader_prim) = stage.prim(shader_path) else {
        return Ok(mat);
    };
    if let Ok(Some(c)) = shader_prim
        .attribute("inputs:diffuseColor")
        .get::<gf::Vec3f>()
    {
        mat.diffuse_rgb = [c.x, c.y, c.z];
    }
    if let Ok(Some(e)) = shader_prim
        .attribute("inputs:emissiveColor")
        .get::<gf::Vec3f>()
    {
        mat.emissive_rgb = [e.x, e.y, e.z];
    }
    if let Ok(Some(m)) = shader_prim.attribute("inputs:metallic").get::<f32>() {
        mat.metallic = m.clamp(0.0, 1.0);
    }
    if let Ok(Some(r)) = shader_prim.attribute("inputs:roughness").get::<f32>() {
        mat.roughness = r.clamp(0.04, 1.0);
    }
    if let Ok(Some(o)) = shader_prim.attribute("inputs:opacity").get::<f32>() {
        mat.opacity = o.clamp(0.0, 1.0);
    }
    Ok(mat)
}

fn triangulate_usd_mesh(
    points: &[gf::Vec3f],
    normals: &[gf::Vec3f],
    uvs: &[gf::Vec2f],
    counts: &[i32],
    face_indices: &[i32],
) -> (Vec<UsdMeshVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(points.len());
    for (idx, pt) in points.iter().enumerate() {
        let nrm = normals.get(idx).copied().unwrap_or(gf::Vec3f {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        });
        let uv = uvs
            .get(idx)
            .copied()
            .unwrap_or(gf::Vec2f { x: 0.0, y: 0.0 });
        vertices.push(UsdMeshVertex {
            position: [pt.x, pt.y, pt.z],
            normal: [nrm.x, nrm.y, nrm.z],
            uv: [uv.x, uv.y],
            occlusion: 1.0,
            tangent: crate::UsdMeshVertex::NO_TANGENT,
            window: crate::WindowLight::NONE,
        });
    }

    let mut out_indices = Vec::with_capacity(face_indices.len());
    let mut cursor = 0_usize;
    for &raw_count in counts {
        let count = usize::try_from(raw_count).unwrap_or(0);
        if count >= 3 {
            let i0 = face_indices
                .get(cursor)
                .and_then(|&v| u32::try_from(v).ok());
            for fan in 1..count.saturating_sub(1) {
                let i1 = face_indices
                    .get(cursor.saturating_add(fan))
                    .and_then(|&v| u32::try_from(v).ok());
                let i2 = face_indices
                    .get(cursor.saturating_add(fan).saturating_add(1))
                    .and_then(|&v| u32::try_from(v).ok());
                if let (Some(a), Some(b), Some(c)) = (i0, i1, i2)
                    && (a as usize) < vertices.len()
                    && (b as usize) < vertices.len()
                    && (c as usize) < vertices.len()
                {
                    out_indices.extend_from_slice(&[a, b, c]);
                }
            }
        }
        cursor = cursor.saturating_add(count);
    }
    (vertices, out_indices)
}

fn usd_err(err: openusd::Error) -> MapAdapterError {
    MapAdapterError::OpenUsd {
        detail: err.to_string(),
    }
}

fn schema_err(err: openusd_schemas::SchemaError) -> MapAdapterError {
    MapAdapterError::OpenUsd {
        detail: err.to_string(),
    }
}
