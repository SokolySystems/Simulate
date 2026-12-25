//! Procedurally built-in vehicles composed directly as [`UsdMeshPart`]s.
//!
//! Every vehicle uses the aircraft root axes the USD pass expects (`+X` right, `+Y`
//! forward, `+Z` up, metres). Articulated parts follow the joint contract of
//! [`UsdAircraftAsset::evaluate_draws`]: geometry is authored with its hinge line along
//! local `+X` (control surfaces) or its spin axis along local `+Y` (propellers and rotors)
//! through the local origin, and `rest_to_aircraft` places that origin on the airframe.

use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, PoisonError},
};

use glam::{DMat4, Mat4, Vec3};

use super::{
    PartRole, PbrMaterial, SurfaceDetail, UsdAircraftAsset, UsdMeshPart, UsdMeshVertex, controls,
};

use crate::MapAdapterError;

mod fixed_wing;
mod lunar_lander;
mod p38_finish;
pub(super) mod shapes;
#[cfg(test)]
mod tests;
pub(super) mod wp3d;
mod wp3d_finish;
mod x500_finish;

use shapes::{Inside, MeshBuilder};

/// Compact ambient occlusion table baked ahead of time for the Holybro X500 V2.
#[cfg(not(feature = "web-lazy-hangar"))]
const X500_OCCLUSION: &[u8] = include_bytes!("builtin/data/x500.ao");

fn x500_occlusion() -> Result<Vec<u8>, MapAdapterError> {
    #[cfg(not(feature = "web-lazy-hangar"))]
    {
        Ok(X500_OCCLUSION.to_vec())
    }
    #[cfg(feature = "web-lazy-hangar")]
    {
        super::runtime_packs::runtime_ao_bytes("x500", "ao/x500.ao")
    }
}

static SHARED_X500: Mutex<Option<Arc<UsdAircraftAsset>>> = Mutex::new(None);
static SHARED_UAV: Mutex<Option<Arc<UsdAircraftAsset>>> = Mutex::new(None);
static SHARED_P38G: Mutex<Option<Arc<UsdAircraftAsset>>> = Mutex::new(None);
static SHARED_WP3D: Mutex<Option<Arc<UsdAircraftAsset>>> = Mutex::new(None);
static SHARED_LANDER: Mutex<Option<Arc<UsdAircraftAsset>>> = Mutex::new(None);

fn shared_procedural(
    slot: &'static Mutex<Option<Arc<UsdAircraftAsset>>>,
    build: fn() -> Result<UsdAircraftAsset, MapAdapterError>,
) -> Result<Arc<UsdAircraftAsset>, MapAdapterError> {
    if let Some(asset) = slot.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        return Ok(Arc::clone(asset));
    }
    let built = Arc::new(build()?);
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(Arc::clone(guard.get_or_insert(built)))
}

impl UsdAircraftAsset {
    /// Returns the process's shared Holybro X500 quadrotor airframe, composing it once.
    pub fn x500_quadrotor_shared() -> Result<Arc<Self>, MapAdapterError> {
        shared_procedural(&SHARED_X500, Self::x500_quadrotor)
    }

    /// Returns the process's shared twin-boom corridor UAV airframe, composing it once.
    pub fn fixed_wing_uav_shared() -> Result<Arc<Self>, MapAdapterError> {
        shared_procedural(&SHARED_UAV, Self::fixed_wing_uav)
    }

    /// Returns the process's shared Lockheed P-38G airframe, composing and baking dials/skin once.
    pub fn p38g_shared() -> Result<Arc<Self>, MapAdapterError> {
        shared_procedural(&SHARED_P38G, Self::p38g)
    }

    /// Returns the process's shared Lockheed WP-3D Orion airframe, composing and baking dials/skin once.
    pub fn wp3d_shared() -> Result<Arc<Self>, MapAdapterError> {
        shared_procedural(&SHARED_WP3D, Self::wp3d)
    }

    /// Returns the process's shared Apollo Lunar Module airframe, composing it once.
    pub fn lunar_lander_shared() -> Result<Arc<Self>, MapAdapterError> {
        shared_procedural(&SHARED_LANDER, Self::lunar_lander)
    }

    /// Builds the Holybro X500 V2 quadrotor from its composed OpenUSD stage
    /// (`vehicles/x500/assets/x500.usda`), with four counter-rotating articulated
    /// rotors (`/X500/Rotors/Rotor0..3`) and a 3-axis articulated EO/IR gimbal
    /// (`/X500/Gimbal/Base -> Yaw -> Roll -> Pitch`).
    pub fn x500_quadrotor() -> Result<Self, MapAdapterError> {
        let mut asset = x500_quadrotor_unskinned(true)?;
        x500_finish::finish(&mut asset);
        Ok(asset)
    }

    /// Builds a twin-boom, high-aspect corridor-mapping UAV with ailerons, inverted-V
    /// ruddervators, a belly nadir optical payload pod, and an articulated pusher propeller.
    pub fn fixed_wing_uav() -> Result<Self, MapAdapterError> {
        assemble("fixed_wing_uav", fixed_wing::parts())
    }

    /// Builds a Lockheed P-38G-13-LO Lightning (`"Miss Virginia"`, `s/n 43-2264`) from the
    /// standalone `sim-p38g` vehicle crate (`vehicles/p38g`), its instrument panel faced with
    /// Indicate's dials of the pack the panel is built for.
    pub fn p38g() -> Result<Self, MapAdapterError> {
        Self::p38g_livery("miss-virginia")
    }

    /// Builds a Lockheed P-38G Lightning dressed in catalog livery `livery_id`
    /// (`"miss-virginia"`, `"bare-metal"`, or `"glacier-girl"`).
    pub fn p38g_livery(livery_id: &str) -> Result<Self, MapAdapterError> {
        let livery = sim_p38g::P38Livery::from_id(livery_id).unwrap_or_default();
        let prims = sim_p38g::p38g_mesh_prims();
        let skin = sim_p38g::P38Skin::for_livery(&prims, livery).map_err(|err| {
            MapAdapterError::OpenUsd {
                detail: format!("P-38G skin: {err}"),
            }
        })?;
        let mut parts: Vec<UsdMeshPart> = prims.into_iter().map(p38_part).collect();
        if livery == sim_p38g::P38Livery::BareMetal {
            apply_p38_bare_metal_unskinned(&mut parts);
        }
        let atlas = p38_dials(&mut parts)?;
        let mut asset = p38_finish::light(parts)?;
        asset.enclosed_cabin = true;
        asset.display_atlas = Some(Arc::new(atlas));
        asset.uv_flood_lamp_m =
            Some(glam::Vec3::from_array(sim_p38g::p38g_uv_flood_lamp_m()).as_dvec3());
        p38_finish::finish(&mut asset, skin);
        Ok(asset)
    }

    /// Builds the P-38G geometry in uniform neutral matte clay (no skin bake) for
    /// silhouette, bevel, and surface-continuity visual inspection.
    pub fn p38g_clay() -> Result<Self, MapAdapterError> {
        let prims = sim_p38g::p38g_mesh_prims();
        let mut parts: Vec<UsdMeshPart> = prims.into_iter().map(p38_part).collect();
        for part in &mut parts {
            if matches!(part.role, PartRole::CabinGlass | PartRole::PropellerDisc) {
                continue;
            }
            part.material = PbrMaterial {
                diffuse_rgb: [0.52, 0.52, 0.52],
                emissive_rgb: [0.0; 3],
                metallic: 0.0,
                roughness: 0.78,
                opacity: 1.0,
            };
            part.detail = SurfaceDetail::default();
        }
        let mut asset = assemble("p38g_clay", parts)?;
        asset.enclosed_cabin = true;
        Ok(asset)
    }

    /// Builds a crewed lunar lander: faceted gold-kapton descent stage, ascent cabin, and
    /// four landing legs with footpads (origin on the footpad contact plane).
    pub fn lunar_lander() -> Result<Self, MapAdapterError> {
        assemble("lunar_lander", lunar_lander::parts())
    }
}

fn apply_p38_bare_metal_unskinned(parts: &mut [UsdMeshPart]) {
    let alclad = PbrMaterial {
        diffuse_rgb: [0.66, 0.68, 0.71],
        emissive_rgb: [0.0; 3],
        metallic: 0.88,
        roughness: 0.25,
        opacity: 1.0,
    };
    for part in parts {
        let p = part.prim_path.as_str();
        let bare = p == "/P38g/Powerplant/TurboHousings"
            || p == "/P38g/Powerplant/IntercoolerLouvers"
            || p == "/P38g/Powerplant/IntercoolerVanes"
            || p == "/P38g/Gondola/AerialMasts"
            || p == "/P38g/Gondola/ShellChuteLips"
            || (p.starts_with("/P38g/Cooling/")
                && !p.ends_with("Liner")
                && !p.ends_with("Actuator"));
        if bare {
            part.material = alclad;
        }
    }
}

pub(super) fn p38_part(prim: sim_p38g::P38MeshPrim) -> UsdMeshPart {
    UsdMeshPart {
        detail: p38_finish::detail(&prim.prim_path),
        surface: crate::usd_aircraft::PartSurface::Material,
        prim_path: prim.prim_path,
        role: PartRole::from_token(prim.role.as_token()),
        material: PbrMaterial {
            diffuse_rgb: prim.material.diffuse_rgb,
            emissive_rgb: prim.material.emissive_rgb,
            metallic: prim.material.metallic,
            roughness: prim.material.roughness,
            opacity: prim.material.opacity,
        },
        double_sided: prim.double_sided,
        rest_to_aircraft: prim.rest_to_aircraft,
        custom_hinge_axis: prim.custom_hinge_axis,
        needle_channel: None,
        control_joints: controls::from_p38(&prim.control_joints),
        vertices: prim
            .vertices
            .into_iter()
            .map(|v| UsdMeshVertex {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                occlusion: 1.0,
                tangent: crate::UsdMeshVertex::NO_TANGENT,
                window: crate::WindowLight::NONE,
            })
            .collect(),
        indices: prim.indices,
    }
}

// Fixed artwork and the moving dials must resolve against the same
// package pin, including the font selected for the lettering.
fn p38_dials(parts: &mut Vec<UsdMeshPart>) -> Result<super::dials::DisplayAtlas, MapAdapterError> {
    let failure = |detail: String| MapAdapterError::OpenUsd {
        detail: format!("P-38G panel {detail}"),
    };
    let spec: sim_pack::SyspackManifest = serde_json::from_str(sim_p38g::p38g_package_source())
        .map_err(|e| failure(e.to_string()))?;
    let pin = spec
        .instrument_pack
        .ok_or_else(|| failure("missing pack pin".into()))?;
    let source = sim_pack::builtin_instrument_pack_source(&pin.id)
        .ok_or_else(|| failure(format!("missing pack {}", pin.id)))?;
    let package = sim_pack::VerifiedSyspack::load_pinned(&source, &pin)
        .map_err(|e| failure(e.to_string()))?;
    let pack = package
        .instrument_pack()
        .ok_or_else(|| failure("missing instruments".into()))?;
    let drawing = package
        .asset("artwork.json")
        .ok_or_else(|| failure("missing instrument artwork".into()))?;
    let artwork = serde_json::from_slice(drawing).map_err(|e| failure(e.to_string()))?;
    let plates = sim_p38g::p38g_placards()
        .into_iter()
        .map(|p| super::dials::Inscription {
            path: format!("/P38g/CockpitInterior/Placards/{}", p.name),
            text: p.text.to_owned(),
            ink_edges: Vec::new(),
            stencil_srgb: p.stencil_ink_srgb(),
        })
        .collect();
    super::dials::attach_pack(parts, pack, plates, artwork, &[])
        .ok_or_else(|| failure("could not assemble display atlas".into()))
}

/// Rejects empty or non-finite geometry so a procedural asset fails loudly at construction.
fn assemble(name: &str, parts: Vec<UsdMeshPart>) -> Result<UsdAircraftAsset, MapAdapterError> {
    assemble_with_occlusion(name, parts, None)
}

/// Like [`assemble`], optionally applying a pre-baked occlusion table.
fn assemble_with_occlusion(
    name: &str,
    parts: Vec<UsdMeshPart>,
    baked: Option<&[u8]>,
) -> Result<UsdAircraftAsset, MapAdapterError> {
    if parts.is_empty() {
        return Err(MapAdapterError::OpenUsd {
            detail: format!("procedural vehicle '{name}' produced zero mesh parts"),
        });
    }
    for part in &parts {
        let finite = part
            .vertices
            .iter()
            .all(|v| v.position.iter().chain(&v.normal).all(|c| c.is_finite()));
        if part.indices.len() < 3 || !finite || !part.rest_to_aircraft.is_finite() {
            return Err(MapAdapterError::OpenUsd {
                detail: format!(
                    "procedural vehicle '{name}' part '{}' has {} indices and finite={finite}",
                    part.prim_path,
                    part.indices.len()
                ),
            });
        }
    }
    Ok(UsdAircraftAsset::airframe_with_occlusion(
        name, parts, baked,
    ))
}

pub(super) fn x500_quadrotor_unskinned(
    use_baked: bool,
) -> Result<UsdAircraftAsset, MapAdapterError> {
    let baked = if use_baked {
        Some(x500_occlusion()?)
    } else {
        None
    };
    let x500_bytes = sim_pack::builtin_usd_layers::x500_usda().map_err(|err| match err {
        sim_pack::PackError::AssetNotLoaded { pack_id } => {
            MapAdapterError::AssetNotLoaded { pack_id }
        }
        other => MapAdapterError::OpenUsd {
            detail: other.to_string(),
        },
    })?;
    super::loader::load_aircraft(
        "x500.usda",
        super::EmbeddedUsdResolver::single("x500.usda", x500_bytes.into()),
        baked.as_deref(),
        None,
    )
}

#[cfg(test)]
pub(super) fn p38g_unskinned(use_baked: bool) -> Result<UsdAircraftAsset, MapAdapterError> {
    let prims = sim_p38g::p38g_mesh_prims();
    let mut parts: Vec<UsdMeshPart> = prims.into_iter().map(p38_part).collect();
    let _ = p38_dials(&mut parts)?;
    let baked = if use_baked {
        Some(p38_finish::occlusion()?)
    } else {
        None
    };
    assemble_with_occlusion("p38g", parts, baked.as_deref())
}

/// One single-sided part at `rest` in the aircraft frame.
fn part(
    path: &str,
    role: PartRole,
    material: PbrMaterial,
    rest: DMat4,
    mesh: MeshBuilder,
) -> UsdMeshPart {
    let (vertices, indices) = mesh.into_buffers();
    UsdMeshPart {
        prim_path: path.to_owned(),
        role,
        material,
        double_sided: false,
        rest_to_aircraft: rest,
        custom_hinge_axis: None,
        needle_channel: None,
        control_joints: Vec::new(),
        detail: SurfaceDetail::default(),
        surface: crate::usd_aircraft::PartSurface::Material,
        vertices,
        indices,
    }
}

/// One part whose geometry is authored directly in the aircraft frame.
fn fixed(path: &str, role: PartRole, material: PbrMaterial, mesh: MeshBuilder) -> UsdMeshPart {
    part(path, role, material, DMat4::IDENTITY, mesh)
}

const fn material(diffuse: [f32; 3], metallic: f32, roughness: f32) -> PbrMaterial {
    PbrMaterial {
        diffuse_rgb: diffuse,
        emissive_rgb: [0.0, 0.0, 0.0],
        metallic,
        roughness,
        opacity: 1.0,
    }
}

const fn glowing(diffuse: [f32; 3], emissive: [f32; 3]) -> PbrMaterial {
    PbrMaterial {
        diffuse_rgb: diffuse,
        emissive_rgb: emissive,
        metallic: 0.0,
        roughness: 0.2,
        opacity: 1.0,
    }
}

/// Woven carbon-fibre laminate.
const CARBON: PbrMaterial = material([0.035, 0.037, 0.042], 0.25, 0.32);
/// Gloss gel-coat composite skin.
const GLOSS_WHITE: PbrMaterial = material([0.82, 0.83, 0.85], 0.0, 0.22);
/// Matte graphite polymer.
const GRAPHITE: PbrMaterial = material([0.10, 0.105, 0.115], 0.05, 0.55);
/// Anodized motor bell.
const ANODIZED: PbrMaterial = material([0.55, 0.56, 0.60], 0.9, 0.3);
/// Optical payload window.
const OPTICAL_GLASS: PbrMaterial = PbrMaterial {
    diffuse_rgb: [0.05, 0.08, 0.12],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.0,
    roughness: 0.05,
    opacity: 0.35,
};

/// Spinner, blades, and motion-blur disc of one rotor whose spin axis is local `+Y`.
fn rotor(
    prefix: &str,
    rest: DMat4,
    radius: f32,
    blades: u32,
    blade_material: PbrMaterial,
) -> Vec<UsdMeshPart> {
    let hub_radius = radius * 0.11;
    let mut spinner = MeshBuilder::new();
    spinner.ellipsoid(
        Vec3::new(0.0, hub_radius * 0.35, 0.0),
        Vec3::new(hub_radius, hub_radius * 1.3, hub_radius),
        16,
        8,
    );
    let mut blade_mesh = MeshBuilder::new();
    for k in 0..blades.max(1) {
        let turn = Mat4::from_rotation_y(TAU * k as f32 / blades.max(1) as f32);
        blade_mesh.append(blade(radius, hub_radius * 0.6), turn);
    }
    let mut disc = MeshBuilder::new();
    disc.disc_xz(radius, 48);
    let mut disc_part = part(
        &format!("{prefix}/Disc"),
        PartRole::PropellerDisc,
        GRAPHITE,
        rest,
        disc,
    );
    disc_part.double_sided = true;
    vec![
        part(
            &format!("{prefix}/Spinner"),
            PartRole::PropellerSpinner,
            ANODIZED,
            rest,
            spinner,
        ),
        part(
            &format!("{prefix}/Blades"),
            PartRole::PropellerBlades,
            blade_material,
            rest,
            blade_mesh,
        ),
        disc_part,
    ]
}

/// One twisted, tapered blade along local `+X` in the rotation (`XZ`) plane.
fn blade(radius: f32, root: f32) -> MeshBuilder {
    const STATIONS: [(f32, f32, f32); 5] = [
        // (span fraction, chord / radius, pitch deg)
        (0.0, 0.10, 32.0),
        (0.25, 0.17, 24.0),
        (0.55, 0.15, 16.0),
        (0.85, 0.10, 11.0),
        (1.0, 0.05, 9.0),
    ];
    let rings: Vec<Vec<Vec3>> = STATIONS
        .iter()
        .map(|&(s, chord, pitch)| {
            let x = root + (radius - root) * s;
            let (sin, cos) = pitch.to_radians().sin_cos();
            let chord_dir = Vec3::new(0.0, sin, -cos);
            let thickness_dir = Vec3::new(0.0, cos, sin);
            let c = chord * radius;
            shapes::aerofoil(
                Vec3::new(x, 0.0, 0.0) - chord_dir * (0.45 * c),
                chord_dir * c,
                thickness_dir * (c * 0.12).max(0.0015),
            )
        })
        .collect();
    let mut mesh = MeshBuilder::new();
    mesh.loft(&rings, true, Inside::Axis);
    mesh
}
