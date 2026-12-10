//! Post-SM4 HST Table 6-5 (`Tab 1-2`) full 3x3 mass, CG, and inertia
//! configurations mapped into scene coordinates (`+X = -V2, +Y = +V1, +Z = +V3`).

use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};
use sim_orbital::MassPropertiesModel;

use crate::frame::{HST_SCM_MATING_PLANE_SCENE_M, SCENE_FROM_VEHICLE, vehicle_in_to_scene_m};

/// Exact international avoirdupois pound-to-kilogram conversion (`kg/lb`).
pub const LB_TO_KG: f64 = 0.453_592_37;

/// Exact `slug-ft^2` to `kg*m^2` conversion factor.
pub const SLUG_FT2_TO_KG_M2: f64 = 1.355_817_948_3;

/// Post-SM4 HST total mass from Table 6-5 (`26,937 lb`).
pub const HST_TABLE_6_5_MASS_LB: f64 = 26_937.0;

/// Post-SM4 HST total mass from Table 6-5 in SI (`12,218.41767 kg`).
pub const HST_TABLE_6_5_MASS_KG: f64 = HST_TABLE_6_5_MASS_LB * LB_TO_KG;

/// Sign applied to a Table 6-5 product of inertia to form the inertia tensor's
/// off-diagonal term (`I_ij = -P_ij`).
pub const ASSUMED_PRODUCT_TO_TENSOR_SIGN: f64 = -1.0;

/// One row from Table 6-5 (`HST Mass Properties Data, Post-SM4, HST Coordinates`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HstTable65Config {
    /// Configuration identifier (`1..=8`).
    pub config_id: u8,
    /// Human-readable configuration label (`HGA / AD / SA3`).
    pub label: &'static str,
    /// High Gain Antenna state (`true` = Deployed, `false` = Stowed).
    pub hga_deployed: bool,
    /// Aperture Door state (`true` = Open, `false` = Closed).
    pub aperture_door_open: bool,
    /// Solar Array 3 rotation angle (`deg`, `0.0` or `90.0`).
    pub sa3_angle_deg: f64,
    /// Spacecraft mass (`lb`).
    pub mass_lb: f64,
    /// Spacecraft mass (`kg`).
    pub mass_kg: f64,
    /// Center of gravity in HST coordinates `[V1, V2, V3]` (`in`).
    pub cg_v_in: [f64; 3],
    /// Principal moments `[I_V1, I_V2, I_V3]` (`slug-ft^2`).
    pub moi_slug_ft2: [f64; 3],
    /// Products `[I_V1V2, I_V1V3, I_V2V3]` (`slug-ft^2`).
    pub poi_slug_ft2: [f64; 3],
    /// Principal moments `[I_V1, I_V2, I_V3]` (`kg*m^2`).
    pub moi_kg_m2: [f64; 3],
    /// Products `[I_V1V2, I_V1V3, I_V2V3]` (`kg*m^2`).
    pub poi_kg_m2: [f64; 3],
}

const fn table65_row(
    config_id: u8,
    label: &'static str,
    (hga_deployed, aperture_door_open, sa3_angle_deg): (bool, bool, f64),
    cg_v_in: [f64; 3],
    moi_slug_ft2: [f64; 3],
    poi_slug_ft2: [f64; 3],
) -> HstTable65Config {
    HstTable65Config {
        config_id,
        label,
        hga_deployed,
        aperture_door_open,
        sa3_angle_deg,
        mass_lb: HST_TABLE_6_5_MASS_LB,
        mass_kg: HST_TABLE_6_5_MASS_KG,
        cg_v_in,
        moi_slug_ft2,
        poi_slug_ft2,
        moi_kg_m2: [
            moi_slug_ft2[0] * SLUG_FT2_TO_KG_M2,
            moi_slug_ft2[1] * SLUG_FT2_TO_KG_M2,
            moi_slug_ft2[2] * SLUG_FT2_TO_KG_M2,
        ],
        poi_kg_m2: [
            poi_slug_ft2[0] * SLUG_FT2_TO_KG_M2,
            poi_slug_ft2[1] * SLUG_FT2_TO_KG_M2,
            poi_slug_ft2[2] * SLUG_FT2_TO_KG_M2,
        ],
    }
}

/// All 8 post-SM4 HST mass property configurations from Table 6-5.
pub const HST_TABLE_6_5_CONFIGS: [HstTable65Config; 8] = [
    table65_row(
        1,
        "HGA Deployed / AD Closed / SA3 0 deg",
        (true, false, 0.0),
        [253.00, 0.68, -7.34],
        [28_917.0, 65_633.0, 69_250.0],
        [-265.0, 1_055.0, -268.0],
    ),
    table65_row(
        2,
        "HGA Deployed / AD Closed / SA3 90 deg",
        (true, false, 90.0),
        [253.04, 0.68, -7.38],
        [27_810.0, 65_661.0, 70_385.0],
        [-285.0, 1_041.0, -248.0],
    ),
    table65_row(
        3,
        "HGA Deployed / AD Open / SA3 0 deg",
        (true, true, 0.0),
        [253.22, 0.68, -7.06],
        [29_030.0, 66_753.0, 70_257.0],
        [-266.0, 1_751.0, -268.0],
    ),
    table65_row(
        4,
        "HGA Deployed / AD Open / SA3 90 deg",
        (true, true, 90.0),
        [253.26, 0.68, -7.10],
        [27_923.0, 66_781.0, 71_391.0],
        [-286.0, 1_737.0, -247.0],
    ),
    table65_row(
        5,
        "HGA Stowed / AD Closed / SA3 0 deg",
        (false, false, 0.0),
        [253.84, 0.68, -7.34],
        [27_443.0, 65_670.0, 70_760.0],
        [-266.0, 1_098.0, -269.0],
    ),
    table65_row(
        6,
        "HGA Stowed / AD Closed / SA3 90 deg",
        (false, false, 90.0),
        [253.88, 0.68, -7.39],
        [26_336.0, 65_697.0, 71_895.0],
        [-286.0, 1_084.0, -248.0],
    ),
    table65_row(
        7,
        "HGA Stowed / AD Open / SA3 0 deg",
        (false, true, 0.0),
        [254.06, 0.68, -7.06],
        [27_555.0, 66_787.0, 71_765.0],
        [-266.0, 1_793.0, -268.0],
    ),
    table65_row(
        8,
        "HGA Stowed / AD Open / SA3 90 deg",
        (false, true, 90.0),
        [254.10, 0.68, -7.10],
        [26_449.0, 66_815.0, 72_899.0],
        [-286.0, 1_779.0, -248.0],
    ),
];

/// Returns `config`'s center of gravity in scene coordinates (`+X = -V2, +Y = +V1, +Z = +V3`, `m`).
#[must_use]
pub fn hst_table65_cg_scene_m(config: &HstTable65Config) -> DVec3 {
    vehicle_in_to_scene_m(DVec3::from_array(config.cg_v_in))
}

/// Returns `config`'s full 3x3 inertia tensor about its center of gravity in scene axes (`kg*m^2`),
/// transformed as `R * I_veh * R^T` with `R` = [`SCENE_FROM_VEHICLE`] and
/// `I_ij = ASSUMED_PRODUCT_TO_TENSOR_SIGN * P_ij`.
#[must_use]
pub fn hst_table65_inertia_scene_kg_m2(config: &HstTable65Config) -> DMat3 {
    let [i1, i2, i3] = config.moi_kg_m2;
    let [p12, p13, p23] = config.poi_kg_m2.map(|p| p * ASSUMED_PRODUCT_TO_TENSOR_SIGN);
    let i_veh = DMat3::from_cols(
        DVec3::new(i1, p12, p13),
        DVec3::new(p12, i2, p23),
        DVec3::new(p13, p23, i3),
    );
    SCENE_FROM_VEHICLE * i_veh * SCENE_FROM_VEHICLE.transpose()
}

/// Returns `config`'s full [`MassPropertiesModel`] in scene axes (`12,218.42 kg`).
#[must_use]
pub fn hst_table65_mass_model(config: &HstTable65Config) -> MassPropertiesModel {
    MassPropertiesModel {
        dry_mass_kg: config.mass_kg,
        dry_inertia_cols: hst_table65_inertia_scene_kg_m2(config).to_cols_array_2d(),
        propellant_inertia_per_kg_cols: [[0.0; 3]; 3],
        uncompensated_idot_factor: 0.0,
    }
}

/// Returns the vector from `config`'s center of gravity to the aft SCM hard-dock mating
/// plane ([`HST_SCM_MATING_PLANE_SCENE_M`]) in scene coordinates (`m`).
#[must_use]
pub fn hst_table65_scm_port_offset_scene_m(config: &HstTable65Config) -> DVec3 {
    HST_SCM_MATING_PLANE_SCENE_M - hst_table65_cg_scene_m(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64, rel_tol: f64) {
        assert!((actual - expected).abs() <= rel_tol * expected.abs().max(1.0));
    }

    #[test]
    fn config1_cg_inertia_and_mating_offset_match_table_6_5() {
        let cfg1 = &HST_TABLE_6_5_CONFIGS[0];
        let cg = hst_table65_cg_scene_m(cfg1);
        close(cg.x, -0.017_272, 1e-6);
        close(cg.y, 4.486_200, 1e-6);
        close(cg.z, -0.186_436, 1e-6);

        let port = hst_table65_scm_port_offset_scene_m(cfg1);
        close(port.x, 0.017_272, 1e-6);
        close(port.y, -4.348_200, 1e-6);
        close(port.z, 0.186_436, 1e-6);

        let i_scene = hst_table65_inertia_scene_kg_m2(cfg1);
        let sym_err = (i_scene - i_scene.transpose()).abs();
        assert!(sym_err.x_axis.max_element() < 1e-12);
        assert!(sym_err.y_axis.max_element() < 1e-12);
        assert!(sym_err.z_axis.max_element() < 1e-12);

        close(i_scene.x_axis.x, cfg1.moi_kg_m2[1], 1e-6);
        close(i_scene.y_axis.y, cfg1.moi_kg_m2[0], 1e-6);
        close(i_scene.z_axis.z, cfg1.moi_kg_m2[2], 1e-6);

        let [p12, p13, p23] = cfg1.poi_kg_m2;
        close(i_scene.x_axis.y, p12, 1e-6);
        close(i_scene.x_axis.z, p23, 1e-6);
        close(i_scene.y_axis.z, -p13, 1e-6);

        let model = hst_table65_mass_model(cfg1);
        close(model.dry_mass_kg, 12_218.417_67, 1e-9);
        assert_eq!(model.dry_inertia_cols, i_scene.to_cols_array_2d());
    }
}
