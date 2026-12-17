//! Audit Groups D (sync/persistence), I (webhooks), `.fpl`/URL exchange, and ViewModels.

use icao_fpl::alerts::{FlightPlanAlertKind, parse_webhook_alert_json};
use icao_fpl::exchange::{
    ExportWaypoint, build_foreflight_launch_url, export_garmin_fpl_xml, parse_route_text_or_url,
};
use icao_fpl::icao::{AerodromeLocation, CruisingLevel, DurationHm, Field18, FlightRules};
use icao_fpl::identity::{AuthSessionGate, PilotContact, PilotProfile, UserId};
use icao_fpl::lifecycle::{FilingAction, apply_lifecycle_action};
use icao_fpl::mock::MockFilingService;
use icao_fpl::plan::{DepartureSchedule, FlightPlanRecord, PlanId};
use icao_fpl::policy::FaaFssPolicy;
use icao_fpl::store::JsonDirStore;
use icao_fpl::traits::{AircraftStore, FlightPlanStore, PilotProfileStore, SyncFilingProvider};
use icao_fpl::vehicle::{
    AircraftTypeDesignator, AvionicsEquipment, Dinghies, Field18Defaults, SurvivalAndAppearance,
    UserVehicle, VehicleId, VehicleIdentity, VehiclePerformance, WakeTurbulenceCategory,
};
use icao_fpl::viewmodel::{
    FlightPlanFormAction, FlightPlanFormState, PilotProfileEditorAction, PilotProfileEditorState,
    VehicleEditorAction, VehicleEditorState,
};
use serde_json::json;

const T0: i64 = 1_700_000_000;

fn sync_vehicle(uid: &UserId) -> Result<UserVehicle, String> {
    Ok(UserVehicle {
        id: VehicleId::new("v-sync")?,
        owner_user_id: uid.clone(),
        display_name: "C172".to_owned(),
        is_default: true,
        identity: VehicleIdentity {
            registration: "N172SP".to_owned(),
            default_callsign: None,
            aircraft_type: AircraftTypeDesignator::Icao("C172".to_owned()),
            wake_turbulence: WakeTurbulenceCategory::Light,
            icao24_hex: None,
            home_base: None,
        },
        avionics: AvionicsEquipment::default(),
        field18_defaults: Field18Defaults::default(),
        sar: SurvivalAndAppearance {
            color_and_markings: "WHITE:BLUE".to_owned(),
            ..SurvivalAndAppearance::default()
        },
        performance: VehiclePerformance::default(),
    })
}

fn build_sync_fixture(
    uid: &UserId,
) -> Result<(PilotProfile, FlightPlanRecord), Box<dyn std::error::Error>> {
    let v = sync_vehicle(uid)?;
    let mut pilot = PilotProfile::new(uid.clone());
    pilot.contact = PilotContact {
        full_name: "Sync Pilot".to_owned(),
        phone: "555-3000".to_owned(),
        home_base: "KEWR".to_owned(),
        home_base_phone: None,
    };
    let mut rec = FlightPlanRecord::new_draft(PlanId::new("sync-1")?, uid.clone(), &v, &pilot, T0);
    rec.plan.departure = Some(AerodromeLocation::parse("KEWR")?);
    rec.plan.destination = Some(AerodromeLocation::parse("KBOS")?);
    rec.plan.departure_schedule = DepartureSchedule::from_minutes_from_now(T0, 30, 0, "UTC");
    rec.plan.route_raw = "DCT".to_owned();
    rec.plan.total_eet = Some(DurationHm::from_hm(1, 30));
    rec.plan.supplementary.fuel_endurance = Some(DurationHm::from_hm(4, 30));
    rec.plan.supplementary.persons_on_board = "2".to_owned();
    Ok((pilot, rec))
}

#[test]
fn d01_d02_d03_persistence_and_three_way_external_amendment_merge() {
    let dir = std::env::temp_dir().join(format!("icao-fpl-sync-{T0}"));
    drop(std::fs::remove_dir_all(&dir));
    let uid = UserId::new("u-sync").unwrap();
    let v = sync_vehicle(&uid).unwrap();
    let (pilot, rec) = build_sync_fixture(&uid).unwrap();

    let store = JsonDirStore::new(&dir);
    store.save_pilot_profile(&pilot).unwrap();
    store.upsert_vehicle(v).unwrap();

    let mut svc = MockFilingService::default();
    let meta = svc.file_plan(&uid, &rec.plan, T0).unwrap();
    let filed = apply_lifecycle_action(
        &rec,
        FilingAction::File {
            provider_plan_id: meta.provider_plan_id.clone(),
            beacon_code: meta.beacon_code.clone(),
        },
        &FaaFssPolicy::default(),
        T0,
    )
    .unwrap();
    store.upsert_plan(filed).unwrap();

    let mut reloaded = JsonDirStore::new(&dir)
        .get_plan(&uid, &PlanId::new("sync-1").unwrap())
        .unwrap()
        .unwrap();
    let (remote_plan, remote_meta) = svc
        .apply_external_amendment(&uid, &meta.provider_plan_id, T0 + 120, |p| {
            p.route_raw = "MERIT V16".to_owned();
            p.cruising_level = CruisingLevel::AltitudeHundredsFt(75);
            p.field18 = Field18::parse("STS/NONRVSM RMK/FSS AMENDED");
            p.supplementary.sar.emergency_radios.elba = true;
            p.supplementary.sar.survival_equipment.maritime = true;
            p.supplementary.sar.jackets.light = true;
            p.supplementary.sar.dinghies = Some(Dinghies {
                count: 1,
                capacity: 4,
                covered: true,
                color: "ORANGE".to_owned(),
            });
        })
        .unwrap();

    reloaded.plan.supplementary.persons_on_board = "3".to_owned();
    let merged = reloaded.reconcile_external_amendment(remote_plan, Some(remote_meta), T0 + 180);
    assert_eq!(merged.plan.route_raw, "MERIT V16");
    assert_eq!(
        merged.plan.cruising_level,
        CruisingLevel::AltitudeHundredsFt(75)
    );
    assert!(merged.plan.supplementary.sar.emergency_radios.elba);
    assert!(merged.plan.supplementary.sar.survival_equipment.maritime);
    assert!(merged.plan.supplementary.sar.jackets.light);
    assert_eq!(
        merged
            .plan
            .supplementary
            .sar
            .dinghies
            .as_ref()
            .unwrap()
            .color,
        "ORANGE"
    );
    assert_eq!(merged.plan.supplementary.persons_on_board, "3");
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn i01_all_12_webhook_alert_types_recognized() {
    for kind in FlightPlanAlertKind::ALL {
        let payload = json!({
            "providerPlanId": "FS-999",
            "alertType": kind.wire_name(),
            "message": format!("Test {}", kind.wire_name()),
        })
        .to_string();
        let parsed = parse_webhook_alert_json(&payload, T0).unwrap();
        assert_eq!(parsed.kind, kind);
        assert!(!kind.handling_policy().is_empty());
    }
}

#[test]
fn phase2_exchange_fpl_and_url_roundtrip() {
    let wps = vec![
        ExportWaypoint {
            ident: "KEWR".to_owned(),
            garmin_type: "AIRPORT".to_owned(),
            region: "US".to_owned(),
            name: "Newark".to_owned(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            altitude_datum_m: 5.5,
            altitude_label: Some("@2000'".to_owned()),
            turn_badge: Some("◎ FO".to_owned()),
        },
        ExportWaypoint {
            ident: "N51".to_owned(),
            garmin_type: "AIRPORT".to_owned(),
            region: "US".to_owned(),
            name: "Solberg".to_owned(),
            latitude_deg: 40.583,
            longitude_deg: -74.736,
            altitude_datum_m: 59.0,
            altitude_label: None,
            turn_badge: None,
        },
    ];
    let xml = export_garmin_fpl_xml(&wps, Some("KEWR TO N51"), "2026-12-15T00:00:00Z").unwrap();
    let parsed = parse_route_text_or_url(&xml).unwrap();
    assert_eq!(parsed.explicit_waypoints.unwrap().len(), 2);
    let url = build_foreflight_launch_url(&wps[..1], Some(115.0), Some(5500)).unwrap();
    assert!(url.contains("foreflightmobile://maps/search?q=KEWR+115kts+5500ft"));
}

#[test]
fn headless_viewmodels_drive_all_editors_and_forms() {
    let uid = UserId::new("u-vm").unwrap();
    let pilot_state = PilotProfileEditorState::new(PilotProfile::new(uid.clone()))
        .reduce(PilotProfileEditorAction::SetFullName {
            value: "Ada Lovelace".to_owned(),
        })
        .reduce(PilotProfileEditorAction::SetPhone {
            value: "555-8888".to_owned(),
        })
        .reduce(PilotProfileEditorAction::SetHomeBase {
            value: "KBOS".to_owned(),
        });
    assert!(pilot_state.can_save);

    let mut v = sync_vehicle(&uid).unwrap();
    v.sar.color_and_markings.clear();
    let v_state = VehicleEditorState::new(v)
        .reduce(VehicleEditorAction::SetAircraftType {
            code: "ZZZZ".to_owned(),
            typ_description: Some("CUSTOM".to_owned()),
            auto_wake: false,
        })
        .reduce(VehicleEditorAction::SetColorAndMarkings {
            value: "YELLOW:BLACK".to_owned(),
        });
    assert!(v_state.requires_typ_description);
    assert!(v_state.can_save);

    let rec = FlightPlanRecord::new_draft(
        PlanId::new("vm-p1").unwrap(),
        uid,
        &v_state.vehicle,
        &pilot_state.profile,
        T0,
    );
    let form = FlightPlanFormState::new(rec, AuthSessionGate::SignedOut, T0).reduce(
        FlightPlanFormAction::SetFlightRules {
            rules: FlightRules::Ifr,
        },
        T0,
    );
    assert!(form.auth_blocked_reason.is_some());
    assert!(form.allow_vfr_nnn_level);
    assert!(
        !form
            .capabilities
            .iter()
            .find(|c| c.action == "file")
            .unwrap()
            .enabled
    );
}

#[test]
fn vehicle_editor_preserves_bundeswehr_tail_and_sanitizes_appearance() {
    let uid = UserId::new("u-bw").unwrap();
    let v = UserVehicle {
        id: VehicleId::new("v-bw").unwrap(),
        owner_user_id: uid.clone(),
        display_name: "Tornado".to_owned(),
        is_default: false,
        identity: VehicleIdentity {
            registration: "N172SP".to_owned(),
            default_callsign: None,
            aircraft_type: AircraftTypeDesignator::Icao("TOR".to_owned()),
            wake_turbulence: WakeTurbulenceCategory::Medium,
            icao24_hex: None,
            home_base: None,
        },
        avionics: AvionicsEquipment::default(),
        field18_defaults: Field18Defaults::default(),
        sar: SurvivalAndAppearance::default(),
        performance: VehiclePerformance::default(),
    };
    let vm = VehicleEditorState::new(v)
        .reduce(VehicleEditorAction::SetRegistration {
            value: " 30+45 ".to_owned(),
        })
        .reduce(VehicleEditorAction::SetColorAndMarkings {
            value: "white：blue 中文!".to_owned(),
        });
    assert_eq!(vm.vehicle.identity.registration, "30+45");
    assert_eq!(vm.vehicle.sar.color_and_markings, "WHITE:BLUE");
    assert!(vm.can_save);
    assert!(vm.vehicle.validate(true).is_empty());
    let mut pilot = PilotProfile::new(uid.clone());
    pilot.contact = PilotContact {
        full_name: "Max".to_owned(),
        phone: "555".to_owned(),
        home_base: "ETSL".to_owned(),
        home_base_phone: None,
    };
    let plan =
        FlightPlanRecord::new_draft(PlanId::new("bw-p1").unwrap(), uid, &vm.vehicle, &pilot, T0);
    assert_eq!(plan.plan.aircraft_id.item7_code(), "3045");
}
