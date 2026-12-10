//! Hubble Space Telescope (`HST`, post-SM4 / STS-125 configuration, May 2009+):
//! - SHA-256 & OpenUSD schema-verified `hst_sm4.usda` (`upAxis = Y`, `metersPerUnit = 1.0`)
//!   with Soft Capture Mechanism (`SCM`), Aft Shroud, 10-bay `SSM`, Forward Light Shield,
//!   hinged Aperture Door, Solar Array III (`SA3`) wings, and twin High-Gain Antennas (`HGA`),
//! - Verified `syspack` component tree (`11,110 kg`, aft-biased `CG` at `y = 4.70 m`,
//!   principal inertia `[77,217, 31,046, 78,754] kg*m^2`),
//! - Canonical `[V1, V2, V3]` ↔ scene frame mapping (`frame`) and post-SM4 Table 6-5 full 3x3
//!   mass properties (`table65`),
//! - `Apas95PortSpec`-compatible aft `SCM` docking interface (`DockingReference` at `[0, 0, 0]`, `-Y`),
//! - Public CelesTrak GP orbital state (NORAD `20580`, COSPAR `1990-037B`, epoch `2026-11-28T11:26:40.614144Z`)
//!   and reboost target orbit builder.

mod frame;
mod mass_properties;
mod orbit;
mod table65;
mod usd_contract;

pub use frame::{
    AFT_BULKHEAD_SCENE_Y_M, AFT_BULKHEAD_STATION_IN, DOCKED_MATE_PLANE_Y_M,
    DOCKED_SERVICER_ORIGIN_SCENE_M, HST_SCM_MATING_PLANE_SCENE_M, INCH_M,
    OTA_SSM_INTERFACE_STATION_IN, SCENE_FROM_VEHICLE, azimuth_from_minus_v3_rad,
    docked_servicer_to_scene_m, scene_dir_to_vehicle, scene_m_to_vehicle_in,
    scene_y_m_to_station_in, station_in_to_scene_y_m, vehicle_dir_to_scene, vehicle_in_to_scene_m,
    vehicle_point_at_azimuth_in,
};

pub use mass_properties::{
    HST_BALLISTIC_COEFFICIENT_KG_M2, HST_CD, HST_CG_Y_M, HST_CR, HST_DRAG_AREA_M2,
    HST_INERTIA_DIAGONAL_KG_M2, HST_MASS_KG, HST_SRP_AREA_M2, HstMassError, hst_component_tree,
    hst_drag_surface, hst_mass_model, hst_scm_docking_port, hst_srp_surface,
};
pub use orbit::{
    HST_COSPAR_ID, HST_GP_ARG_PERIGEE_DEG, HST_GP_ECCENTRICITY, HST_GP_EPOCH_ISO_UTC,
    HST_GP_INCLINATION_DEG, HST_GP_MEAN_ANOMALY_DEG, HST_GP_MEAN_MOTION_REV_DAY, HST_GP_RAAN_DEG,
    HST_NORAD_ID, HstOrbitSummary, hst_gp_epoch, hst_initial_plant_state, hst_orbit_summary,
    hst_reboost_target_orbit,
};
pub use table65::{
    ASSUMED_PRODUCT_TO_TENSOR_SIGN, HST_TABLE_6_5_CONFIGS, HST_TABLE_6_5_MASS_KG,
    HST_TABLE_6_5_MASS_LB, HstTable65Config, LB_TO_KG, SLUG_FT2_TO_KG_M2, hst_table65_cg_scene_m,
    hst_table65_inertia_scene_kg_m2, hst_table65_mass_model, hst_table65_scm_port_offset_scene_m,
};
pub use usd_contract::{
    EXPECTED_HST_USD_SHA256, HST_APERTURE_HINGE_PIVOT_M, HST_SA_PORT_PIVOT_M,
    HST_SA_STARBOARD_PIVOT_M, HST_SCM_PORT_POS_M, HstArticulatedTransforms, HstArticulationState,
    HstUsdContractReport, HstUsdError, hst_loaded_package, hst_package, hst_package_source,
    hst_usd_bytes, verify_hst_usd_contract,
};
