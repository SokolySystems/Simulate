use super::feedback::fit_polar;
use super::{AceBridgeError, AceVehicleInputs};
use crate::{PackError, builtin_c172_package, builtin_p38g_package};

fn vehicle(id: &str, engines: f64, area: &str, omit: Option<&str>) -> Vec<u8> {
    let mut params = serde_json::json!({
        "engine.count": { "unit": "1", "value": { "value": engines, "unit": "1" } },
        "wing.area": serde_json::from_str::<serde_json::Value>(area).unwrap_or_default(),
        "wing.span": { "unit": "ft", "value": { "value": 36.0, "unit": "ft" } },
        "aero.cd0": { "unit": "1", "value": { "value": 0.031, "unit": "1" } },
        "aero.oswald": { "unit": "1", "value": { "value": 0.78, "unit": "1" } },
        "propeller.efficiency": { "unit": "1", "value": { "value": 0.8, "unit": "1" } },
        "engine.bsfc": { "unit": "kg/kWh", "value": { "value": 0.26, "unit": "kg/kWh" } }
    });
    if let (Some(key), Some(map)) = (omit, params.as_object_mut()) {
        map.remove(key);
    }
    serde_json::to_vec(&serde_json::json!({ "id": id, "name": id, "parameters": params }))
        .unwrap_or_default()
}

const AREA_M2: &str = r#"{ "unit": "m^2", "value": { "value": 16.17, "unit": "m^2" } }"#;

#[test]
fn units_are_converted_to_si() {
    let inputs =
        AceVehicleInputs::from_vehicle_json("v.json", &vehicle("v", 1.0, AREA_M2, None)).unwrap();
    assert!((inputs.wing_span_m - 36.0 * 0.3048).abs() < 1e-12);
    assert_eq!(inputs.wing_area_m2, 16.17);
    assert_eq!(inputs.engine_count, 1);
    assert_eq!(inputs.bsfc_kg_per_kwh, Some(0.26));
}

#[test]
fn a_missing_required_parameter_is_refused_not_defaulted() {
    let bytes = vehicle("v", 1.0, AREA_M2, Some("aero.cd0"));
    let error = AceVehicleInputs::from_vehicle_json("v.json", &bytes).unwrap_err();
    assert!(
        matches!(&error, AceBridgeError::MissingParameter { parameter, .. } if parameter == "aero.cd0"),
        "{error}"
    );
}

#[test]
fn an_unknown_unit_is_refused() {
    let area = r#"{ "unit": "acre", "value": { "value": 0.004, "unit": "acre" } }"#;
    let error =
        AceVehicleInputs::from_vehicle_json("v.json", &vehicle("v", 1.0, area, None)).unwrap_err();
    assert!(
        matches!(&error, AceBridgeError::UnsupportedUnit { unit, .. } if unit == "acre"),
        "{error}"
    );
}

#[test]
fn a_fractional_engine_count_is_refused() {
    let error = AceVehicleInputs::from_vehicle_json("v.json", &vehicle("v", 1.5, AREA_M2, None))
        .unwrap_err();
    assert!(
        matches!(error, AceBridgeError::InvalidEngineCount { .. }),
        "{error}"
    );
}

#[test]
fn a_twin_design_against_a_single_engine_package_fails_loudly() {
    let package = builtin_c172_package().unwrap();
    let id = package.manifest().id.clone();
    let twin =
        AceVehicleInputs::from_vehicle_json("v.json", &vehicle(&id, 2.0, AREA_M2, None)).unwrap();
    let error = twin.check_package(&package).unwrap_err();
    assert!(
        matches!(
            error,
            PackError::AceBridge(AceBridgeError::EngineCountMismatch {
                declared: 2,
                flown: 1,
                ..
            })
        ),
        "{error}"
    );
}

#[test]
fn a_twin_design_matches_a_twin_package() {
    let package = builtin_p38g_package().unwrap();
    let id = package.manifest().id.clone();
    let twin =
        AceVehicleInputs::from_vehicle_json("v.json", &vehicle(&id, 2.0, AREA_M2, None)).unwrap();
    twin.check_package(&package).unwrap();
    let single = AceVehicleInputs {
        engine_count: 1,
        ..twin
    };
    assert!(single.check_package(&package).is_err());
}

#[test]
fn a_package_from_another_design_is_refused() {
    let package = builtin_c172_package().unwrap();
    let other =
        AceVehicleInputs::from_vehicle_json("v.json", &vehicle("other", 1.0, AREA_M2, None))
            .unwrap();
    let error = other.check_package(&package).unwrap_err();
    assert!(
        matches!(
            error,
            PackError::AceBridge(AceBridgeError::PackageMismatch { .. })
        ),
        "{error}"
    );
}

#[test]
fn the_polar_fit_recovers_a_parabolic_polar() {
    let points: Vec<(f64, f64)> = [0.3, 0.5, 0.7, 0.9]
        .iter()
        .map(|cl| (*cl, 0.028 + 0.05 * cl * cl))
        .collect();
    let (cd0, k) = fit_polar(&points).unwrap();
    assert!((cd0 - 0.028).abs() < 1e-12 && (k - 0.05).abs() < 1e-12);
    assert_eq!(fit_polar(&points[..2]), None);
    let falling: Vec<(f64, f64)> = points.iter().map(|(cl, cd)| (*cl, 0.2 - cd)).collect();
    assert_eq!(fit_polar(&falling), None);
}

fn synthetic_performance(
    package_id: &str,
    area_m2: f64,
    span_m: f64,
    glide_polar: Vec<crate::calibration::results::GlideSample>,
) -> crate::calibration::results::DesignPerformanceReport {
    use crate::AirspeedEnvelope;
    use crate::calibration::results::{DesignPerformanceReport, ReferenceGeometry};
    DesignPerformanceReport {
        package_id: package_id.to_owned(),
        package_name: package_id.to_owned(),
        empty_mass_kg: 760.0,
        usable_fuel_kg: 140.0,
        usable_fuel_gal: 51.0,
        nominal_payload_kg: 211.0,
        reference_gross_mass_kg: 1111.0,
        vs0_kcas: 40.0,
        vs1_kcas: 48.0,
        vx_kcas: 62.0,
        max_climb_angle_deg: 7.5,
        vy_kcas: 74.0,
        sea_level_roc_fpm: 730.0,
        vg_kcas: 68.0,
        max_lift_to_drag: 9.1,
        glide_nm_per_1000ft: 1.5,
        va_kcas: 99.0,
        max_level_speed_sl_ktas: 122.0,
        service_ceiling_ft: 14500.0,
        absolute_ceiling_ft: 15800.0,
        climb_profile: Vec::new(),
        cruise_polar: Vec::new(),
        payload_range: Vec::new(),
        mission_profiles: Vec::new(),
        synthesized_envelope: AirspeedEnvelope {
            type_designator: "C172".to_owned(),
            reference_document: "Test".to_owned(),
            reference_mass_kg: 1111.0,
            positive_limit_g: 3.8,
            negative_limit_g: -1.52,
            vs0_kt: 40.0,
            vs1_kt: 48.0,
            vfe_kt: 85.0,
            vfe_takeoff_kt: None,
            vr_kt: None,
            vx_kt: Some(62.0),
            vy_kt: Some(74.0),
            vg_kt: Some(68.0),
            va_ref_kt: Some(99.0),
            vref_kt: None,
            vno_kt: 129.0,
            vne_kt: 163.0,
        },
        glide_polar,
        reference: ReferenceGeometry {
            wing_area_m2: area_m2,
            wing_span_m: span_m,
            engine_count: 1,
        },
    }
}

#[test]
fn isa_density_and_shell_quoted_updates_match_contract() {
    use super::feedback::{AceFeedbackRow, build_ace_feedback_report};
    use crate::calibration::results::GlideSample;

    let density = super::feedback::isa_density_check_for_tests(1_500.0);
    let expected =
        sim_atmosphere::isa_at_geopotential(sim_atmosphere::geometric_to_geopotential_m(1_500.0))
            .unwrap()
            .density_kg_m3;
    assert!((density - expected).abs() < 1e-12);

    let pkg = builtin_c172_package().unwrap();
    let inputs = AceVehicleInputs::from_vehicle_json(
        "v.json",
        &vehicle(&pkg.manifest().id, 1.0, AREA_M2, None),
    )
    .unwrap();
    let glides = [0.4_f64, 0.6, 0.8]
        .into_iter()
        .map(|cl| GlideSample {
            kcas: 90.0 / cl.sqrt(),
            lift_to_drag: cl / (0.03 + 0.05 * cl * cl),
        })
        .collect();
    let perf = synthetic_performance(
        &pkg.manifest().id,
        inputs.wing_area_m2,
        inputs.wing_span_m,
        glides,
    );
    let report = build_ace_feedback_report(
        &inputs,
        std::path::Path::new("/tmp/my 'c172' dir/vehicle.json"),
        &perf,
    )
    .unwrap();
    let _: &[AceFeedbackRow] = &report.rows;
    assert_eq!(report.updates.len(), 1);
    assert_eq!(report.updates[0].parameter, "aero.oswald");
    let cmd = report.aex_edit_command.as_deref().unwrap();
    assert!(cmd.contains("'/tmp/my '\\''c172'\\'' dir/vehicle.json'"));
}
