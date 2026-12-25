//! Finish, part conversion, and display-atlas baking for the Lockheed WP-3D Orion
//! (`sim-wp3d`): exterior stressed skin baked via [`Wp3dSkin`], live flight-deck
//! dials + fixed mission/flight-deck artwork displays, engraved placards and checklists baked
//! into [`DisplayAtlas`], and micro-grain procedural detail on unskinned interior/gear parts.

use sim_wp3d::{SkinQuery, Wp3dMeshPrim, Wp3dSkin};

use crate::MapAdapterError;
use crate::usd_aircraft::finish::{Relief, SurfaceDetail};
use crate::usd_aircraft::skin::{SkinLayout, SkinSample, SkinSource, SkinTexel};
use crate::usd_aircraft::{
    PartRole, PartSurface, PbrMaterial, UsdAircraftAsset, UsdMeshPart, UsdMeshVertex, controls,
    dials,
};

/// The WP-3D's bake: 4096 texels a side gives crisp NOAA typography, panel seams,
/// flush rivets, and four-engine exhaust soot, with the ORM pack at half resolution.
pub(super) const SKIN_LAYOUT: SkinLayout = SkinLayout {
    side: 4096,
    gutter: 4,
    half_orm: true,
};

/// [`Wp3dSkin`] sampled for each texel of the CPU skin bake.
struct Wp3dSkinSource {
    skin: Wp3dSkin,
    /// Prim path of each part, by index.
    paths: Vec<String>,
}

impl SkinSource for Wp3dSkinSource {
    fn sample(&self, texel: &SkinTexel) -> SkinSample {
        let part = self.paths.get(texel.part).map_or("", String::as_str);
        let paint = self.skin.sample(&SkinQuery {
            part,
            position: texel.position,
            normal: texel.normal,
            tangent: texel.tangent,
            bitangent: texel.bitangent,
            sky: texel.occlusion,
            footprint_m: texel.footprint_m,
        });
        SkinSample {
            albedo: paint.albedo,
            occlusion: paint.occlusion,
            roughness: paint.roughness,
            metallic: paint.metallic,
            normal: paint.normal,
        }
    }
}

/// Paints the assembled WP-3D: bakes `skin` onto its exterior stressed skin prims.
pub(super) fn finish(asset: &mut UsdAircraftAsset, skin: Wp3dSkin) {
    let source = Wp3dSkinSource {
        skin,
        paths: asset.parts.iter().map(|p| p.prim_path.clone()).collect(),
    };
    asset.bake_skin(SKIN_LAYOUT, &source, skinned);
}

/// Whether `part` is painted by the WP-3D's baked skin atlas.
pub(super) fn skinned(part: &UsdMeshPart) -> bool {
    Wp3dSkin::paints(&part.prim_path)
}

/// Converts a standalone [`Wp3dMeshPrim`] into a renderer [`UsdMeshPart`].
pub(super) fn wp3d_part(prim: Wp3dMeshPrim) -> UsdMeshPart {
    UsdMeshPart {
        detail: detail(&prim.prim_path),
        surface: if prim.prim_path == "/Wp3d/Hardware/DorsalHfWires" {
            PartSurface::Strand {
                radius_m: sim_wp3d::HF_WIRE_RADIUS_M,
            }
        } else {
            PartSurface::Material
        },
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
        control_joints: controls::from_wp3d(&prim.control_joints),
        vertices: prim
            .vertices
            .into_iter()
            .map(|v| UsdMeshVertex {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                occlusion: 1.0,
                tangent: UsdMeshVertex::NO_TANGENT,
                window: crate::WindowLight::NONE,
            })
            .collect(),
        indices: prim.indices,
    }
}

/// Resolves the WP-3D's pinned `wp3d-orion` instrument pack and bakes all live
/// flight-deck dials, all flight-deck `.../empty` & mission-cabin `.../print` fixed
/// artwork screens, and all flight-deck placards into a shared [`dials::DisplayAtlas`].
pub(super) fn wp3d_dials(
    parts: &mut Vec<UsdMeshPart>,
) -> Result<dials::DisplayAtlas, MapAdapterError> {
    let failure = |detail: String| MapAdapterError::OpenUsd {
        detail: format!("WP-3D panel {detail}"),
    };
    let spec: sim_pack::SyspackManifest = serde_json::from_str(sim_wp3d::wp3d_package_source())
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
    let plates = sim_wp3d::wp3d_placards()
        .into_iter()
        .map(|p| dials::Inscription {
            path: format!("/Wp3d/FlightDeck/Placards/{}", p.name),
            text: p.text.to_owned(),
            ink_edges: Vec::new(),
            stencil_srgb: p.stencil_ink_srgb(),
        })
        .collect();
    dials::attach_pack(parts, pack, plates, artwork, &[])
        .ok_or_else(|| failure("could not assemble display atlas".into()))
}

/// Procedural micro-surface finish of an unskinned WP-3D part at `prim_path`.
pub(super) fn detail(prim_path: &str) -> SurfaceDetail {
    let path = prim_path.trim_start_matches("/Wp3d/");
    match path {
        p if p.contains("Glass")
            || p.contains("Lens")
            || p.contains("Light")
            || p.contains("Lamp")
            || p.contains("Beacon")
            || p.contains("Strobe")
            || p.ends_with("/empty")
            || p.ends_with("/print")
            || p.starts_with("FlightDeck/Placards/") =>
        {
            SurfaceDetail::default()
        }
        p if p.ends_with("/BayInterior") || p.ends_with("Liner") => SurfaceDetail {
            panel_pitch_m: [0.0; 3],
            weathering: 0.45,
            grain_pitch_m: 0.0022,
            ..SurfaceDetail::default()
        },
        p if p.starts_with("Gear/") || p.contains("/Blade") => SurfaceDetail {
            grain_pitch_m: if p.contains("Wheel") && !p.ends_with("Hub") {
                0.0045
            } else {
                0.0018
            },
            weathering: if p.ends_with("Piston") { 0.0 } else { 0.18 },
            ..SurfaceDetail::default()
        },
        p if p.starts_with("MissionCabin/") || p.starts_with("FlightDeck/") => {
            let (relief, grain_pitch_m, weathering) = cabin_relief(p);
            SurfaceDetail {
                relief,
                grain_pitch_m,
                weathering,
                ..SurfaceDetail::default()
            }
        }
        _ => SurfaceDetail::default(),
    }
}

/// Relief, pitch in metres and weathering of a cabin part. The weaves are those of the crew
/// seats and deck in `cockpit_01`; the headrests' and backrests' pitches come from the spectra
/// of the same patches there and in our picture of it, the others from the seat widths, and the
/// smudges of handled paint and the creases, which are assumed.
fn cabin_relief(path: &str) -> (Relief, f32, f32) {
    let ends = |names: &[&str]| names.iter().any(|name| path.ends_with(name));
    if ends(&["Headrest"]) {
        (Relief::Ribbed, 0.0021, 0.05)
    } else if ends(&["Upholstery"]) {
        (Relief::Cellular, 0.0033, 0.08)
    } else if ends(&["Sheepskin"]) {
        (Relief::Fleece, 0.0090, 0.0)
    } else if ends(&["Harness", "Webbing"]) {
        (Relief::Webbing, 0.0022, 0.08)
    } else if ends(&["OrangeCushions", "LifeVests", "Pouches", "Pouch"]) {
        (Relief::Waffle, 0.0030, 0.08)
    } else if ends(&["Shell/Floor"]) {
        (Relief::Tread, 0.0095, 0.30)
    } else if ends(&["GlareshieldCover", "DoorwayCurtain"]) {
        (Relief::Wrinkled, 0.055, 0.10)
    } else if path.starts_with("FlightDeck/InstrumentPanel/") {
        (Relief::Handled, 0.030, 0.0)
    } else if path.starts_with("FlightDeck/") {
        (Relief::Handled, 0.045, 0.12)
    } else {
        (Relief::Handled, 0.060, 0.12)
    }
}
