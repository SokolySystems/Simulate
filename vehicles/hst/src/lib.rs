//! Hubble Space Telescope (`HST`, post-SM4 / STS-125 configuration, May 2009+):
//! - SHA-256 & OpenUSD schema-verified `hst_sm4.usda` (`upAxis = Y`, `metersPerUnit = 1.0`)
//!   with Soft Capture Mechanism (`SCM`), Aft Shroud, 10-bay `SSM`, Forward Light Shield,
//!   hinged Aperture Door, Solar Array III (`SA3`) wings, and twin High-Gain Antennas (`HGA`),
//! - Verified `syspack` component tree (`11,110 kg`, aft-biased `CG` at `y = 4.70 m`,
//!   principal inertia `[77,217, 31,046, 78,754] kg*m^2`),
//! - `Apas95PortSpec`-compatible aft `SCM` docking interface (`DockingReference` at `[0, 0, 0]`, `-Y`),
//! - Public CelesTrak GP orbital state (NORAD `20580`, COSPAR `1990-037B`, epoch `2026-11-28T11:26:40.614144Z`)
//!   and reboost target orbit builder.

mod mass_properties;
mod orbit;
mod usd_contract;

pub use mass_properties::{
    HST_BALLISTIC_COEFFICIENT_KG_M2, HST_CD, HST_CG_Y_M, HST_CR, HST_DRAG_AREA_M2,
    HST_INERTIA_DIAGONAL_KG_M2, HST_MASS_KG, HST_SRP_AREA_M2, HstMassError, hst_component_tree,
    hst_drag_surface, hst_mass_model, hst_scm_docking_port, hst_srp_surface,
};
pub use orbit::{
    HST_COSPAR_ID, HST_GP_ARG_PERIGEE_DEG, HST_GP_ECCENTRICITY, HST_GP_EPOCH_ISO_UTC,
    HST_GP_EPOCH_UNIX_S, HST_GP_INCLINATION_DEG, HST_GP_MEAN_ANOMALY_DEG,
    HST_GP_MEAN_MOTION_REV_DAY, HST_GP_RAAN_DEG, HST_NORAD_ID, HstOrbitSummary, hst_gp_epoch,
    hst_initial_plant_state, hst_orbit_summary, hst_reboost_target_orbit,
};
pub use usd_contract::{
    EXPECTED_HST_USD_SHA256, HST_APERTURE_HINGE_PIVOT_M, HST_SA_PORT_PIVOT_M,
    HST_SA_STARBOARD_PIVOT_M, HST_SCM_PORT_POS_M, HstArticulatedTransforms, HstArticulationState,
    HstUsdContractReport, HstUsdError, hst_loaded_package, hst_package, hst_package_source,
    hst_usd_bytes, verify_hst_usd_contract,
};
