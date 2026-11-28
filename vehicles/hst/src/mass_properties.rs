//! Post-SM4 Hubble Space Telescope (`HST`, STS-125, May 2009+) mass properties,
//! aerodynamic/SRP cross-sections, `syspack` component tree verification, and
//! aft Soft Capture Mechanism (`SCM`) docking interface specification.
//!
//! ## Reference Provenance
//! - **Total mass (`11,110.0 kg`)**: NASA Hubble Space Telescope Fact Sheet / ESA post-SM4
//!   operational mass (`~11,110 kg` / `24,500 lb`).
//! - **Inertia tensor (`[77,217, 31,046, 78,754] kg*m^2`)**: NASA/Goddard Pointing Control
//!   System principal moments (`J = diag(31046, 77217, 78754) kg*m^2` in `(V1, V2, V3)`,
//!   Markley & Crassidis / AIAA HST attitude dynamics literature), mapped to vessel body axes
//!   `+X = V2` (SA3 axis), `+Y = +V1` (optical/roll axis), `+Z = V3` (HGA axis).
//! - **Center of gravity (`y = 4.70 m`)**: Aft-biased CG along `+Y` (`+V1`) forward of the aft
//!   `SCM` capture plane (`y = 0.0 m`; `4.10 m` forward of the `y = 0.60 m` aft shroud bulkhead,
//!   reflecting Lockheed *Space Telescope Systems Description Handbook* `V1_CG ≈ 253 in` driven by
//!   the primary mirror and aft science instrument bays).
//! - **Drag & SRP cross-section (`46.5 m^2`, `C_D = 2.2`, `C_R = 1.25`)**: Orbit-averaged
//!   effective projected area across the `13.20 m × 4.27 m` OTA/SSM cylinder and twin
//!   `7.10 m × 2.60 m` SA3 wings (`B = m / (C_D A) ≈ 108.6 kg/m^2`).

use glam::DVec3;
use mbd_core::{MassProperties, MbdError};
use sim_orbital::{Apas95PortSpec, DragSurface, MassPropertiesModel, SrpSurface};
use syspack::SyspackError;
use thiserror::Error;

use crate::usd_contract::{HST_SCM_PORT_POS_M, hst_package};

/// Post-SM4 operational mass of the Hubble Space Telescope (`kg`, NASA/ESA SM4 reference).
pub const HST_MASS_KG: f64 = 11_110.0;

/// Center of gravity along body `+Y` (`+V1` optical axis) forward of the aft `SCM` capture plane (`m`).
pub const HST_CG_Y_M: f64 = 4.70;

/// Principal moments of inertia `[Ixx (V2), Iyy (V1 roll), Izz (V3)]` about the CG (`kg*m^2`).
pub const HST_INERTIA_DIAGONAL_KG_M2: [f64; 3] = [77_217.0, 31_046.0, 78_754.0];

/// Orbit-averaged aerodynamic drag reference area $A_{\text{drag}}$ (`m^2`, hull + SA3 wings).
pub const HST_DRAG_AREA_M2: f64 = 46.5;

/// Free-molecular LEO drag coefficient $C_D$ (dimensionless).
pub const HST_CD: f64 = 2.2;

/// Ballistic coefficient $B = m / (C_D A_{\text{drag}})$ (`kg/m^2`).
pub const HST_BALLISTIC_COEFFICIENT_KG_M2: f64 = HST_MASS_KG / (HST_CD * HST_DRAG_AREA_M2);

/// Orbit-averaged solar radiation pressure effective area $A_{\text{SRP}}$ (`m^2`).
pub const HST_SRP_AREA_M2: f64 = 46.5;

/// Solar radiation pressure reflectivity coefficient $C_R$ (dimensionless, `1` absorb .. `2` mirror).
pub const HST_CR: f64 = 1.25;

/// Errors emitted while validating `HST`'s `syspack` component mass and inertia properties.
#[derive(Debug, Error)]
pub enum HstMassError {
    /// Failed to load or SHA-256-verify `HST` `syspack.json`.
    #[error("syspack error: {0}")]
    Syspack(#[from] SyspackError),
    /// Multibody component tree failed validation or mass summation.
    #[error("component tree error: {0}")]
    Mbd(#[from] MbdError),
    /// Component tree mass, CG, or inertia did not match canonical `HST` constants.
    #[error("mass properties mismatch: {0}")]
    Mismatch(String),
}

/// Returns `HST`'s canonical [`MassPropertiesModel`] in CG-centered body axes (`X=V2, Y=V1, Z=V3`).
#[must_use]
pub fn hst_mass_model() -> MassPropertiesModel {
    MassPropertiesModel::diagonal(HST_MASS_KG, HST_INERTIA_DIAGONAL_KG_M2, [0.0; 3])
}

/// Returns `HST`'s orbital atmospheric [`DragSurface`] (`B = m / (C_D A)`).
#[must_use]
pub const fn hst_drag_surface() -> DragSurface {
    DragSurface {
        ballistic_coefficient_kg_m2: HST_BALLISTIC_COEFFICIENT_KG_M2,
    }
}

/// Returns `HST`'s orbital cannonball [`SrpSurface`].
#[must_use]
pub const fn hst_srp_surface() -> SrpSurface {
    SrpSurface {
        area_m2: HST_SRP_AREA_M2,
        reflectivity_coefficient: HST_CR,
    }
}

/// Returns `HST`'s aft Soft Capture Mechanism (`SCM`) docking interface as an [`Apas95PortSpec`]
/// relative to `HST`'s CG (`pos_body_m = [0, -4.70, 0] m`, `outward_axis_body = -Y`).
#[must_use]
pub fn hst_scm_docking_port() -> Apas95PortSpec {
    Apas95PortSpec::standard(
        HST_SCM_PORT_POS_M - DVec3::new(0.0, HST_CG_Y_M, 0.0),
        DVec3::NEG_Y,
    )
}

/// Loads `HST`'s `syspack.json` [`mbd_core::ComponentTree`], evaluates composite mass properties,
/// and verifies that total mass, CG, and principal inertia match canonical constants within `1e-6`.
pub fn hst_component_tree() -> Result<MassProperties, HstMassError> {
    let pkg = hst_package()?;
    let props = pkg.tree().mass_properties()?;
    if (props.total_mass_kg - HST_MASS_KG).abs() > 1.0e-6 {
        return Err(HstMassError::Mismatch(format!(
            "total mass {} kg != expected {HST_MASS_KG} kg",
            props.total_mass_kg
        )));
    }
    let expected_cg = DVec3::new(0.0, HST_CG_Y_M, 0.0);
    if (props.cg_body_m - expected_cg).length() > 1.0e-6 {
        return Err(HstMassError::Mismatch(format!(
            "CG {:?} m != expected {expected_cg:?} m",
            props.cg_body_m
        )));
    }
    let diag = [
        props.inertia_cg_body.x_axis.x,
        props.inertia_cg_body.y_axis.y,
        props.inertia_cg_body.z_axis.z,
    ];
    for (i, (&got, &exp)) in diag
        .iter()
        .zip(HST_INERTIA_DIAGONAL_KG_M2.iter())
        .enumerate()
    {
        if (got - exp).abs() > 1.0e-4 {
            return Err(HstMassError::Mismatch(format!(
                "principal inertia axis {i} = {got} kg*m^2 != expected {exp} kg*m^2"
            )));
        }
    }
    Ok(props)
}
