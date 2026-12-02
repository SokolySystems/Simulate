//! Embedded `hst_sm4.usda` package loader, SHA-256 & OpenUSD schema verification,
//! and parent-`Xform` articulation kinematics for `/HST/ApertureDoor` and `/HST/SolarArrays/{Port,Starboard}`.
//!
//! ## Coordinate Convention (`upAxis = "Y"`, `metersPerUnit = 1.0`)
//! - Origin `[0, 0, 0]`: center of the aft Soft Capture Mechanism (`SCM`) capture plane (`/HST/SCM/DockingReference`).
//! - `+Y`: forward along the optical axis (`+V1`), length `13.20 m` from `y = 0.0` to aperture lip (`y = 13.20 m`).
//! - `±X`: Solar Array III (`SA3`) drive axis (`±V2`), span `18.70 m` (`±9.35 m`).
//! - `±Z`: High-Gain Antenna (`HGA`) booms and aperture door hinge (`±V3`).

use std::{
    borrow::Cow,
    io::{self, Cursor},
    time::SystemTime,
};

use glam::{DMat4, DQuat, DVec3};
use openusd::{
    ar::{Asset, AssetBuffer, ResolvedPath, Resolver},
    gf, sdf,
    tf::Token,
    usd::{PrimPredicate, SchemaBase, Stage},
};
use openusd_schemas::geom::{self, PointBasedSchema, XformCache};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sim_pack::{LoadedSyspack, PackError};
use syspack::{MemoryPackageSource, SyspackError, VerifiedSyspack};
use thiserror::Error;

const HST_MANIFEST_BYTES: &[u8] = include_bytes!("../syspack.json");
const HST_USD_ASSET_PATH: &str = "assets/hst_sm4.usda";
const HST_USD_BYTES: &[u8] = include_bytes!("../assets/hst_sm4.usda");

/// Expected SHA-256 hex digest of `assets/hst_sm4.usda`.
pub const EXPECTED_HST_USD_SHA256: &str =
    "a89366dae637852efb644967fcf5da8aa278e0e01abd9c6d38822888c31bb0f9";

/// Position of `/HST/SCM/DockingReference` in `/HST` coordinates (`m`, center of SCM capture plane).
pub const HST_SCM_PORT_POS_M: DVec3 = DVec3::ZERO;

/// Hinge pivot of `/HST/ApertureDoor` in `/HST` coordinates (`m`, `+Z` rim at `y = 13.05 m`).
pub const HST_APERTURE_HINGE_PIVOT_M: DVec3 = DVec3::new(0.0, 13.05, 1.525);

/// Drive pivot of `/HST/SolarArrays/Port` (`-X` SA3 wing root) in `/HST` coordinates (`m`).
pub const HST_SA_PORT_PIVOT_M: DVec3 = DVec3::new(-2.25, 6.20, 0.0);

/// Drive pivot of `/HST/SolarArrays/Starboard` (`+X` SA3 wing root) in `/HST` coordinates (`m`).
pub const HST_SA_STARBOARD_PIVOT_M: DVec3 = DVec3::new(2.25, 6.20, 0.0);

const REQUIRED_PRIMS: &[&str] = &[
    "/HST",
    "/HST/SCM",
    "/HST/SCM/DockingReference",
    "/HST/SCM/OuterRing",
    "/HST/SCM/BerthingClamps",
    "/HST/SCM/CaptureRing",
    "/HST/SCM/GuidePetals",
    "/HST/SCM/RnsRetroreflectors",
    "/HST/SCM/OpticalTarget",
    "/HST/AftShroud",
    "/HST/AftShroud/AscsRadiator",
    "/HST/AftShroud/FhstBaffles",
    "/HST/AftShroud/GrFixtures",
    "/HST/SSM",
    "/HST/ForwardShell",
    "/HST/ForwardShell/MagneticTorquers",
    "/HST/ForwardShell/LightShield",
    "/HST/ForwardShell/Baffle",
    "/HST/ForwardShell/PrimaryMirror",
    "/HST/ForwardShell/SecondaryMirror",
    "/HST/ApertureDoor",
    "/HST/SolarArrays/Port",
    "/HST/SolarArrays/Starboard",
    "/HST/HGA/PlusZ",
    "/HST/HGA/MinusZ",
];

const EXPECTED_DOOR_XFORM_OP_ORDER: &[&str] = &[
    "xformOp:translate:pivot",
    "xformOp:rotateX:angle",
    "!invert!xformOp:translate:pivot",
];

/// Errors emitted while loading or verifying `HST`'s OpenUSD asset contract.
#[derive(Debug, Error)]
pub enum HstUsdError {
    /// `syspack` manifest or asset verification failed.
    #[error("syspack verification error: {0}")]
    Pack(#[from] SyspackError),
    /// SHA-256 digest mismatch on `hst_sm4.usda`.
    #[error("USD SHA-256 mismatch: expected {expected}, got {actual}")]
    Sha256Mismatch {
        /// Expected hex digest.
        expected: String,
        /// Observed hex digest.
        actual: String,
    },
    /// OpenUSD stage or schema error.
    #[error("OpenUSD error: {0}")]
    OpenUsd(String),
    /// A required prim or geometric invariant was violated.
    #[error("USD contract violation: {0}")]
    ContractViolation(String),
}

/// Verified geometry, prim hierarchy, and pivot report extracted from `assets/hst_sm4.usda`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HstUsdContractReport {
    /// Verified SHA-256 hex digest.
    pub sha256_hex: String,
    /// Total `UsdGeomMesh` prim count in `/HST`.
    pub mesh_prim_count: usize,
    /// Minimum vertex `X` coordinate (`m`, port SA3 tip ~`-9.38`).
    pub min_x_m: f64,
    /// Maximum vertex `X` coordinate (`m`, starboard SA3 tip ~`+9.38`).
    pub max_x_m: f64,
    /// Minimum vertex `Y` coordinate (`m`, SCM capture plane `0.0`).
    pub min_y_m: f64,
    /// Maximum vertex `Y` coordinate (`m`, forward light shield lip `13.20`).
    pub max_y_m: f64,
    /// Minimum vertex `Z` coordinate (`m`, `-Z` HGA dish ~`-4.33`).
    pub min_z_m: f64,
    /// Maximum vertex `Z` coordinate (`m`, `+Z` HGA dish ~`+4.33`).
    pub max_z_m: f64,
    /// Verified `/HST/SCM/DockingReference` translation (`m`).
    pub scm_docking_reference_m: [f64; 3],
    /// Verified `/HST/ApertureDoor` hinge pivot (`m`).
    pub aperture_hinge_pivot_m: [f64; 3],
    /// Verified `/HST/ApertureDoor` rest `xformOp:rotateX:angle` (`deg`, `0.0`).
    pub aperture_door_angle_deg: f32,
    /// Verified `/HST/SolarArrays/Port` drive pivot (`m`).
    pub sa_port_pivot_m: [f64; 3],
    /// Verified `/HST/SolarArrays/Starboard` drive pivot (`m`).
    pub sa_starboard_pivot_m: [f64; 3],
}

/// Returns the embedded [`MemoryPackageSource`] for `HST` (`syspack.json` + `hst_sm4.usda`).
#[must_use]
pub fn hst_package_source() -> MemoryPackageSource {
    MemoryPackageSource::from_embedded(HST_MANIFEST_BYTES, &[(HST_USD_ASSET_PATH, HST_USD_BYTES)])
}

/// Loads and SHA-256-verifies the `HST` [`VerifiedSyspack`].
pub fn hst_package() -> Result<VerifiedSyspack, SyspackError> {
    VerifiedSyspack::load(&hst_package_source())
}

/// Loads and validates the `HST` simulator [`LoadedSyspack`].
pub fn hst_loaded_package() -> Result<LoadedSyspack, PackError> {
    LoadedSyspack::load(&hst_package_source())
}

/// Returns the raw embedded bytes of `assets/hst_sm4.usda`.
#[must_use]
pub const fn hst_usd_bytes() -> &'static [u8] {
    HST_USD_BYTES
}

/// Loads `hst_sm4.usda` in memory and verifies all hierarchy, dimension, and pivot contracts.
pub fn verify_hst_usd_contract() -> Result<HstUsdContractReport, HstUsdError> {
    let _pkg = hst_package()?;
    let sha_hex = verify_usd_sha256()?;
    let resolver = SingleBufferUsdResolver {
        identifier: "hst_sm4.usda".to_owned(),
        bytes: AssetBuffer::from(HST_USD_BYTES),
    };
    let stage = Stage::builder()
        .schema_registry(openusd_schemas::schema_registry())
        .resolver(resolver)
        .open("hst_sm4.usda")
        .map_err(|e| HstUsdError::OpenUsd(e.to_string()))?;

    verify_required_prims(&stage)?;
    let (mesh_count, min_v, max_v) = measure_stage_bounds(&stage)?;
    let scm_ref = read_vec3d_attr(&stage, "/HST/SCM/DockingReference", "xformOp:translate")?;
    let hinge_pivot = read_vec3d_attr(&stage, "/HST/ApertureDoor", "xformOp:translate:pivot")?;
    let door_angle_deg = read_f32_attr(&stage, "/HST/ApertureDoor", "xformOp:rotateX:angle")?;
    verify_xform_op_order(&stage, "/HST/ApertureDoor", EXPECTED_DOOR_XFORM_OP_ORDER)?;
    let sa_port_pivot =
        read_vec3d_attr(&stage, "/HST/SolarArrays/Port", "xformOp:translate:pivot")?;
    let sa_stbd_pivot = read_vec3d_attr(
        &stage,
        "/HST/SolarArrays/Starboard",
        "xformOp:translate:pivot",
    )?;
    validate_stage_invariants(
        min_v,
        max_v,
        scm_ref,
        hinge_pivot,
        door_angle_deg,
        sa_port_pivot,
        sa_stbd_pivot,
    )?;

    Ok(HstUsdContractReport {
        sha256_hex: sha_hex,
        mesh_prim_count: mesh_count,
        min_x_m: min_v.x,
        max_x_m: max_v.x,
        min_y_m: min_v.y,
        max_y_m: max_v.y,
        min_z_m: min_v.z,
        max_z_m: max_v.z,
        scm_docking_reference_m: scm_ref.to_array(),
        aperture_hinge_pivot_m: hinge_pivot.to_array(),
        aperture_door_angle_deg: door_angle_deg,
        sa_port_pivot_m: sa_port_pivot.to_array(),
        sa_starboard_pivot_m: sa_stbd_pivot.to_array(),
    })
}

fn verify_usd_sha256() -> Result<String, HstUsdError> {
    let digest = Sha256::digest(HST_USD_BYTES);
    let mut sha_hex = String::with_capacity(64);
    for b in digest {
        sha_hex.push_str(&format!("{b:02x}"));
    }
    if sha_hex != EXPECTED_HST_USD_SHA256 {
        return Err(HstUsdError::Sha256Mismatch {
            expected: EXPECTED_HST_USD_SHA256.to_owned(),
            actual: sha_hex,
        });
    }
    Ok(sha_hex)
}

fn verify_required_prims(stage: &Stage) -> Result<(), HstUsdError> {
    for &prim_path in REQUIRED_PRIMS {
        let path = sdf::Path::try_from(prim_path)
            .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
        stage.prim(path).map_err(|e| {
            HstUsdError::ContractViolation(format!("missing prim {prim_path}: {e}"))
        })?;
    }
    Ok(())
}

fn validate_stage_invariants(
    min_v: DVec3,
    max_v: DVec3,
    scm_ref: DVec3,
    hinge_pivot: DVec3,
    door_angle_deg: f32,
    sa_port_pivot: DVec3,
    sa_stbd_pivot: DVec3,
) -> Result<(), HstUsdError> {
    if min_v.y.abs() > 1.0e-3 || (max_v.y - 13.20).abs() > 1.0e-3 {
        return Err(HstUsdError::ContractViolation(format!(
            "unexpected Y bounds [{}, {}], expected [0.0, 13.20]",
            min_v.y, max_v.y
        )));
    }
    let span_x = max_v.x - min_v.x;
    if !(18.6..=18.9).contains(&span_x) {
        return Err(HstUsdError::ContractViolation(format!(
            "unexpected SA3 wingspan {span_x:.3} m (expected ~18.7 m)"
        )));
    }
    let span_z = max_v.z - min_v.z;
    if !(8.0..=9.0).contains(&span_z) {
        return Err(HstUsdError::ContractViolation(format!(
            "unexpected HGA Z span {span_z:.3} m (expected 8.0..9.0 m)"
        )));
    }
    if (scm_ref - HST_SCM_PORT_POS_M).length() > 1.0e-5 {
        return Err(HstUsdError::ContractViolation(format!(
            "bad SCM DockingReference position {scm_ref:?}"
        )));
    }
    if (hinge_pivot - HST_APERTURE_HINGE_PIVOT_M).length() > 1.0e-5 || door_angle_deg.abs() > 1.0e-5
    {
        return Err(HstUsdError::ContractViolation(format!(
            "bad ApertureDoor pivot {hinge_pivot:?} or rest angle {door_angle_deg}"
        )));
    }
    if (sa_port_pivot - HST_SA_PORT_PIVOT_M).length() > 1.0e-5
        || (sa_stbd_pivot - HST_SA_STARBOARD_PIVOT_M).length() > 1.0e-5
    {
        return Err(HstUsdError::ContractViolation(format!(
            "bad SA3 pivots {sa_port_pivot:?} / {sa_stbd_pivot:?}"
        )));
    }
    Ok(())
}

fn measure_stage_bounds(stage: &Stage) -> Result<(usize, DVec3, DVec3), HstUsdError> {
    let mut paths: Vec<sdf::Path> = Vec::new();
    stage
        .traverse(PrimPredicate::DEFAULT_PROXIES, |p| paths.push(p.clone()))
        .map_err(|e| HstUsdError::OpenUsd(e.to_string()))?;

    let mut xform_cache = XformCache::default();
    let mut mesh_count = 0_usize;
    let mut min_v = DVec3::splat(f64::INFINITY);
    let mut max_v = DVec3::splat(f64::NEG_INFINITY);

    for path in &paths {
        let mesh = geom::Mesh::get(stage, path.clone())
            .map_err(|e| HstUsdError::OpenUsd(e.to_string()))?;
        let Some(mesh) = mesh else {
            continue;
        };
        let gf_mat = xform_cache
            .local_to_world_transform(mesh.prim())
            .map_err(|e| HstUsdError::OpenUsd(e.to_string()))?;
        let mat = DMat4::from_cols_array(&gf_mat.0);
        let pts = mesh
            .points()
            .map_err(|e| HstUsdError::OpenUsd(e.to_string()))?
            .unwrap_or_default();
        if pts.is_empty() {
            continue;
        }
        mesh_count = mesh_count.wrapping_add(1);
        for pt in pts {
            let w = mat.transform_point3(DVec3::new(
                f64::from(pt.x),
                f64::from(pt.y),
                f64::from(pt.z),
            ));
            min_v = min_v.min(w);
            max_v = max_v.max(w);
        }
    }
    Ok((mesh_count, min_v, max_v))
}

fn read_vec3d_attr(stage: &Stage, prim_path: &str, attr_name: &str) -> Result<DVec3, HstUsdError> {
    let path = sdf::Path::try_from(prim_path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    let prim = stage
        .prim(path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    let val = prim
        .attribute(attr_name)
        .get::<gf::Vec3d>()
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}.{attr_name}: {e}")))?
        .ok_or_else(|| {
            HstUsdError::ContractViolation(format!("missing {prim_path}.{attr_name}"))
        })?;
    Ok(DVec3::new(val.x, val.y, val.z))
}

fn read_f32_attr(stage: &Stage, prim_path: &str, attr_name: &str) -> Result<f32, HstUsdError> {
    let path = sdf::Path::try_from(prim_path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    let prim = stage
        .prim(path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    prim.attribute(attr_name)
        .get::<f32>()
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}.{attr_name}: {e}")))?
        .ok_or_else(|| HstUsdError::ContractViolation(format!("missing {prim_path}.{attr_name}")))
}

fn verify_xform_op_order(
    stage: &Stage,
    prim_path: &str,
    expected: &[&str],
) -> Result<(), HstUsdError> {
    let path = sdf::Path::try_from(prim_path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    let prim = stage
        .prim(path)
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}: {e}")))?;
    let order = prim
        .attribute("xformOpOrder")
        .get::<Vec<Token>>()
        .map_err(|e| HstUsdError::OpenUsd(format!("{prim_path}.xformOpOrder: {e}")))?
        .ok_or_else(|| {
            HstUsdError::ContractViolation(format!("missing {prim_path}.xformOpOrder"))
        })?;
    let got: Vec<&str> = order.iter().map(Token::as_str).collect();
    if got != expected {
        return Err(HstUsdError::ContractViolation(format!(
            "{prim_path}.xformOpOrder = {got:?}, expected {expected:?}"
        )));
    }
    Ok(())
}

/// Real-time articulation state of `HST`'s hinged aperture door and Solar Array III wings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HstArticulationState {
    /// Aperture door opening angle (`deg`, `0.0` = closed over light shield, clamped to `[0.0, 110.0]`).
    pub aperture_door_deg: f64,
    /// Solar Array III sun-tracking drive angle about `±X` (`deg`, clamped to `[-180.0, 180.0]`).
    pub solar_array_angle_deg: f64,
}

/// Articulated local-to-vessel (`upAxis = Y`) transforms for `HST`'s moving subtrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HstArticulatedTransforms {
    /// Transform for `/HST/ApertureDoor` relative to `/HST`.
    pub aperture_door_to_hst: DMat4,
    /// Transform for `/HST/SolarArrays/Port` relative to `/HST`.
    pub solar_array_port_to_hst: DMat4,
    /// Transform for `/HST/SolarArrays/Starboard` relative to `/HST`.
    pub solar_array_starboard_to_hst: DMat4,
}

impl HstArticulationState {
    /// Evaluates exact parent-pivot `DMat4` transforms matching the `xformOpOrder` in `hst_sm4.usda`.
    #[must_use]
    pub fn evaluate_transforms(&self) -> HstArticulatedTransforms {
        let door_rad = self.aperture_door_deg.clamp(0.0, 110.0).to_radians();
        let sa_rad = self.solar_array_angle_deg.clamp(-180.0, 180.0).to_radians();
        HstArticulatedTransforms {
            aperture_door_to_hst: pivot_rotate_x_mat4(HST_APERTURE_HINGE_PIVOT_M, door_rad),
            solar_array_port_to_hst: pivot_rotate_x_mat4(HST_SA_PORT_PIVOT_M, sa_rad),
            solar_array_starboard_to_hst: pivot_rotate_x_mat4(HST_SA_STARBOARD_PIVOT_M, sa_rad),
        }
    }
}

fn pivot_rotate_x_mat4(pivot_m: DVec3, angle_rad: f64) -> DMat4 {
    let q = DQuat::from_rotation_x(angle_rad);
    DMat4::from_translation(pivot_m) * DMat4::from_quat(q) * DMat4::from_translation(-pivot_m)
}

#[derive(Clone)]
struct SingleBufferUsdResolver {
    identifier: String,
    bytes: AssetBuffer,
}

impl Resolver for SingleBufferUsdResolver {
    fn create_identifier(&self, asset_path: &str, _anchor: Option<&ResolvedPath>) -> String {
        asset_path
            .trim_start_matches("./")
            .trim_start_matches('/')
            .to_owned()
    }

    fn resolve(&self, asset_path: &str) -> Option<ResolvedPath> {
        let norm = asset_path.trim_start_matches("./").trim_start_matches('/');
        (norm == self.identifier || asset_path.ends_with(&self.identifier))
            .then(|| ResolvedPath::new(self.identifier.clone()))
    }

    fn resolve_for_new_asset(&self, asset_path: &str) -> Option<ResolvedPath> {
        self.resolve(asset_path)
    }

    fn open_asset(&self, resolved_path: &ResolvedPath) -> io::Result<Box<dyn Asset>> {
        if resolved_path.to_string_lossy() == self.identifier {
            Ok(Box::new(Cursor::new(self.bytes.clone())))
        } else {
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("missing embedded USD asset '{}'", resolved_path.display()),
            ))
        }
    }

    fn in_memory_identifier<'a>(&self, asset_path: &'a str) -> Cow<'a, str> {
        Cow::Borrowed(asset_path)
    }

    fn get_modification_timestamp(
        &self,
        _asset_path: &str,
        _resolved_path: &ResolvedPath,
    ) -> Option<SystemTime> {
        None
    }

    fn identity(&self) -> String {
        "hst-embedded-usd".to_owned()
    }
}
