use super::*;
use sim_core::ControlInputs;
use sim_scenario::SimTimeScale;

const BATCH: &str = r#"{"schema_version":1,"player_id":"a","spawns":[
{"id":"a","aircraft_id":"c172s","livery_id":"n642sp","mode":{"kind":"parked_geodetic","lat_deg":51.18488,"lon_deg":128.43941,"heading_deg":246.0,"props_idle":true}},
{"id":"b","aircraft_id":"c172p","livery_id":"d-ecjb","mode":{"kind":"parked_geodetic","lat_deg":51.1824,"lon_deg":128.44127,"heading_deg":64.25}}
]}"#;

#[test]
fn rejects_ambiguous_or_invalid_requests() {
    for argv in [
        vec!["--scene"],
        vec!["--demo=ny-vz", "--scene=file"],
        vec!["--scene=file", "--scene", "file"],
        vec!["--player=a"],
        vec!["--check-scene"],
    ] {
        assert!(SceneRequest::parse(argv.into_iter().map(str::to_owned)).is_err());
    }
    let args = ["--scene", "a file.json", "--player=b", "--check-scene"];
    assert!(crate::weather_rig::parse_startup_args(args.map(str::to_owned)).is_ok());
    let opts = SceneRequest::parse(args.map(str::to_owned))
        .unwrap()
        .unwrap();
    assert!(opts.check);
    assert_eq!(opts.path, PathBuf::from("a file.json"));
    assert_eq!(opts.player.as_deref(), Some("b"));
    assert!(Scene::parse(BATCH.as_bytes(), Some("missing")).is_err());
    for (before, after) in [
        ("51.18488", "91"),
        ("128.44127", "-181"),
        ("246.0", "360"),
        ("heading_deg", "heading"),
        (r#""b""#, r#""a""#),
        ("parked_geodetic", "orbit"),
    ] {
        assert!(Scene::parse(BATCH.replace(before, after).as_bytes(), None).is_err());
    }
}

#[test]
fn player_switches_without_duplicate_and_restart_keeps_stand() -> Result<(), AppSimError> {
    for (id, vehicle, lat, lon, yaw, other) in [
        (
            None,
            FreeFlightVehicle::JsbsimC172,
            51.18488,
            128.43941,
            246.0,
            64.25,
        ),
        (
            Some("b"),
            FreeFlightVehicle::JsbsimC172p,
            51.1824,
            128.44127,
            64.25,
            246.0,
        ),
    ] {
        let (mut flight, view) = Scene::parse(BATCH.as_bytes(), id)?.start(Flight::new()?)?;
        assert_eq!(view, OperatorViewportMode::Chase);
        assert_eq!(flight.free_vehicle(), Some(vehicle));
        assert!(flight.spawned_on_ground());
        let npcs = flight.evaluate_npcs(Geodetic::from_degrees(0., 0., 2000.));
        assert_eq!(npcs.len(), 1);
        let traffic = npcs.first().unwrap();
        assert!((traffic.heading_rad.to_degrees() - other).abs() < 1e-6);
        assert_ne!(traffic.ground_height_msl_m, Some(2000.));
        let initial = flight.vehicle_state();
        let actual = ecef_to_geodetic(initial.position_ecef);
        assert!((actual.lat_deg() - lat).abs() < 1e-5 && (actual.lon_deg() - lon).abs() < 1e-5);
        assert!((heading_rad(&initial).to_degrees().rem_euclid(360.) - yaw).abs() < 0.01);
        flight.advance_by(
            0.2,
            ControlInputs {
                yaw: 0.8,
                ..ControlInputs::default()
            },
            SimTimeScale::RealTime,
        )?;
        assert!(flight.articulation().rudder_rad.abs() > 0.01);
        flight.restart()?;
        assert!((flight.vehicle_state().position_ecef - initial.position_ecef).length() < 0.01);
        assert_eq!(flight.npc_count(), 1);
    }
    Ok(())
}

#[test]
fn missing_traffic_or_paint_aborts_the_whole_launch() -> Result<(), AppSimError> {
    for key in ["c172p", "d-ecjb"] {
        let def = Scene::parse(BATCH.replace(key, "unavailable").as_bytes(), None)?;
        assert!(def.start(Flight::new()?).is_err());
    }
    Ok(())
}
