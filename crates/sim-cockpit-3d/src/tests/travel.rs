use glam::DMat4;
use sim_aircraft_systems::{Cockpit, ControlKind, Panel};
use sim_core::ControlWork;

use super::{ctrl, detents_2, mark, range_of};
use crate::{Cockpit3dError, CockpitScene, PoseBuffer};

fn one_panel(controls: Vec<sim_aircraft_systems::Control>) -> Cockpit {
    Cockpit {
        panels: vec![Panel {
            id: "travel".to_owned(),
            title: "Travel".to_owned(),
            controls,
            indicators: Vec::new(),
        }],
    }
}

#[test]
fn asymmetric_range_stands_at_zero_travel_at_rest() {
    let cockpit = one_panel(vec![ctrl(
        "col.pitch",
        ControlKind::Lever,
        range_of(-15.0, 19.0, "deg", Vec::new()),
        None,
    )]);
    let json = r#"{
      "schema_version": 1,
      "controls": [{
        "id": "col.pitch",
        "prims": {"moving": ["/R/Col"], "follow": []},
        "touch": [{"prims": ["/R/Col"], "centre": [0, 1, 0], "axes": [[1,0,0],[0,1,0],[0,0,1]], "half": [0.02,0.02,0.1]}],
        "motion": [{"type": "turn", "origin": [0, 1, 0], "axis": [1, 0, 0], "travel": {"least": -0.2, "most": 0.2}}]
      }]
    }"#;
    let scene = CockpitScene::from_json(json, &cockpit).unwrap();
    let id = cockpit.find("col.pitch").unwrap();
    let prim = scene.prim_index("/R/Col").unwrap();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();

    scene.evaluate(&pos, &Default::default(), &mut poses);
    let rest_m = poses.prim_transform(prim).unwrap();
    assert!(rest_m.abs_diff_eq(DMat4::IDENTITY, 1e-12), "{rest_m:?}");

    for (value, expected_rad) in [
        (-15.0, -0.2_f64),
        (-7.5, -0.1),
        (0.0, 0.0),
        (9.5, 0.1),
        (19.0, 0.2),
    ] {
        cockpit.work(&mut pos, id, ControlWork::To(value)).unwrap();
        scene.evaluate(&pos, &Default::default(), &mut poses);
        let m = poses.prim_transform(prim).unwrap();
        let angle = m.y_axis.z.atan2(m.y_axis.y);
        assert!(
            (angle - expected_rad).abs() < 1e-9,
            "at {value}: got {angle}, expected {expected_rad}"
        );
    }
}

#[test]
fn validation_rejects_non_zero_travel_at_rest() {
    let bad_detent = one_panel(vec![ctrl(
        "sw.a",
        ControlKind::Toggle,
        detents_2("OFF", "ON", false, 0),
        None,
    )]);
    let json_det = r#"{"schema_version":1,"controls":[{"id":"sw.a","prims":{"moving":["/R/A"],"follow":[]},
      "touch":[],"motion":[{"type":"turn","origin":[0,0,0],"axis":[1,0,0],"travel":{"OFF":0.1,"ON":0.5}}]}]}"#;
    assert!(matches!(
        CockpitScene::from_json(json_det, &bad_detent),
        Err(Cockpit3dError::NonZeroRestTravel { .. })
    ));

    let bad_least = one_panel(vec![ctrl(
        "lev.a",
        ControlKind::Lever,
        range_of(0.0, 100.0, "pct", Vec::new()),
        None,
    )]);
    let json_least = r#"{"schema_version":1,"controls":[{"id":"lev.a","prims":{"moving":["/R/A"],"follow":[]},
      "touch":[],"motion":[{"type":"slide","origin":[0,0,0],"axis":[0,1,0],"travel":{"least":0.05,"most":0.2}}]}]}"#;
    assert!(matches!(
        CockpitScene::from_json(json_least, &bad_least),
        Err(Cockpit3dError::NonZeroRestTravel { .. })
    ));

    let bad_most = one_panel(vec![ctrl(
        "lev.b",
        ControlKind::Lever,
        range_of(-10.0, -2.0, "deg", Vec::new()),
        None,
    )]);
    let json_most = r#"{"schema_version":1,"controls":[{"id":"lev.b","prims":{"moving":["/R/B"],"follow":[]},
      "touch":[],"motion":[{"type":"slide","origin":[0,0,0],"axis":[0,1,0],"travel":{"least":-0.2,"most":0.05}}]}]}"#;
    assert!(matches!(
        CockpitScene::from_json(json_most, &bad_most),
        Err(Cockpit3dError::NonZeroRestTravel { .. })
    ));

    let bad_marks = one_panel(vec![ctrl(
        "lev.c",
        ControlKind::Lever,
        range_of(
            0.0,
            1.0,
            "norm",
            vec![mark("IDLE", 0.0, 0.05), mark("MAX", 1.0, 0.05)],
        ),
        None,
    )]);
    let json_marks = r#"{"schema_version":1,"controls":[{"id":"lev.c","prims":{"moving":["/R/C"],"follow":[]},
      "touch":[],"motion":[{"type":"slide","origin":[0,0,0],"axis":[0,1,0],"travel":{"IDLE":0.05,"MAX":0.2}}]}]}"#;
    assert!(matches!(
        CockpitScene::from_json(json_marks, &bad_marks),
        Err(Cockpit3dError::NonZeroRestTravel { .. })
    ));
}

#[test]
fn a_fitting_can_be_drawn_on_while_parked_off() -> Result<(), String> {
    let inventory = one_panel(vec![ctrl(
        "master",
        ControlKind::Toggle,
        detents_2("off", "on", false, 0),
        None,
    )]);
    let json = r#"{"schema_version":1,"fittings":[
        {"id":"master","panel":"travel","prims":{"moving":["/P/Lever"]},
         "motion":[{"type":"turn","origin":[0,0,0],"axis":[1,0,0],
                    "drawn_at":"on","travel":{"off":0.35,"on":0.0}}]},
        {"id":"extra","panel":"travel","prims":{"moving":["/P/Other"]}}
    ]}"#;
    let scene = CockpitScene::from_json(json, &inventory).map_err(|e| e.to_string())?;
    assert_eq!(scene.control_count(), 1);
    assert!(scene.prim_index("/P/Other").is_none());
    let lever = scene.prim_index("/P/Lever").ok_or("missing lever")?;
    let id = inventory.find("master").ok_or("missing master")?;
    let mut positions = inventory.at_rest();
    let mut poses = PoseBuffer::default();
    for (detent, angle) in [(0, 0.35), (1, 0.0)] {
        inventory
            .work(&mut positions, id, ControlWork::ToDetent(detent))
            .map_err(|e| format!("{e:?}"))?;
        scene.evaluate(&positions, &Default::default(), &mut poses);
        let transform = poses.prim_transform(lever).ok_or("missing pose")?;
        assert!(transform.abs_diff_eq(DMat4::from_rotation_x(angle), 1e-12));
    }
    for broken in [
        json.replace(r#""drawn_at":"on""#, r#""drawn_at":"off""#),
        json.replace(r#""drawn_at":"on""#, r#""drawn_at":"typo""#),
        json.replace(r#""panel":"travel""#, r#""panel":"other""#),
        json.replace(r#""panel":"travel","#, ""),
    ] {
        assert!(CockpitScene::from_json(&broken, &inventory).is_err());
    }
    Ok(())
}

#[test]
fn a_full_flap_gate_steps_by_mark_in_both_directions() -> Result<(), String> {
    use crate::{PointerEvent, PointerSession};
    let mut grip = ctrl(
        "flaps",
        ControlKind::Lever,
        range_of(
            0.,
            30.00001,
            "deg",
            vec![
                mark("UP", 0., 0.05),
                mark("10", 10., 0.05),
                mark("20", 20., 0.05),
                mark("FULL", 30., 0.05),
            ],
        ),
        None,
    );
    grip.role = Some(sim_aircraft_systems::Role::FlapLever);
    let json = r#"{"schema_version":1,"controls":[{"id":"flaps",
        "prims":{"moving":["/R/Flaps"]},
        "touch":[{"centre":[0,1,0],"axes":[[1,0,0],[0,0,1],[0,-1,0]],"half":[0.01,0.02,0.01]}],
        "motion":[{"type":"turn","axis":[1,0,0],"origin":[0,1,0],
                   "travel":{"UP":0,"10":0.12,"20":0.21,"FULL":0.3}}]}]}"#;
    for (initial, steps, goal) in [
        (0., 1, 10.),
        (9.99, 1, 20.),
        (13., -1, 10.),
        (30., 1, 30.),
        (30.00001, -1, 20.),
        (0., 3, 30.),
    ] {
        let cockpit = one_panel(vec![grip.clone()]);
        let mut pos = cockpit.at_rest();
        let id = cockpit.find("flaps").ok_or("missing lever")?;
        cockpit
            .work(&mut pos, id, ControlWork::To(initial))
            .map_err(|e| format!("{e:?}"))?;
        let scene = CockpitScene::from_json(json, &cockpit).map_err(|e| e.to_string())?;
        let mut poses = PoseBuffer::default();
        scene.evaluate(&pos, &Default::default(), &mut poses);
        let event = PointerEvent::Wheel {
            ray: super::ray_to(0., 1., 0.),
            steps,
        };
        let actions = PointerSession::default().handle(
            event,
            sim_core::SimInstant::START,
            &cockpit,
            &scene,
            &pos,
            &poses,
        );
        for action in actions {
            cockpit
                .carry_out(&mut pos, &action)
                .map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(pos.value(id), Some(goal));
    }
    Ok(())
}

#[test]
fn a_fixed_aperture_accepts_downward_scroll_and_drag_without_posing_a_mesh()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::{PointerEvent, PointerSession};
    let cockpit = one_panel(vec![ctrl(
        "trim",
        ControlKind::Lever,
        range_of(-0.38, 0.33, "rad", vec![]),
        None,
    )]);
    let id = cockpit.find("trim").ok_or("missing trim")?;
    let scene = CockpitScene::from_json(
        r#"{
        "schema_version":1, "controls":[{"id":"trim", "increases_down":true,
        "touch":[{"centre":[0,1,0],"axes":[[1,0,0],[0,0,1],[0,-1,0]],"half":[0.006,0.01,0.006]}]}]
    }"#,
        &cockpit,
    )?;
    assert!(scene.reaches(id));
    assert!(scene.prim_paths().is_empty());
    let ray = super::ray_to(0., 1., 0.);
    for sign in [-1, 1] {
        for drag in [true, false] {
            let mut pos = cockpit.at_rest();
            let mut poses = PoseBuffer::default();
            scene.evaluate(&pos, &Default::default(), &mut poses);
            let mut session = PointerSession::default();
            let mut send = |event| {
                let actions = session.handle(
                    event,
                    sim_core::SimInstant::START,
                    &cockpit,
                    &scene,
                    &pos,
                    &poses,
                );
                super::apply_all(&cockpit, &mut pos, &actions);
            };
            if drag {
                send(PointerEvent::Press { hand: 0, ray });
                send(PointerEvent::Drag {
                    hand: 0,
                    delta_px: [0., 12. * f64::from(sign)],
                });
                send(PointerEvent::Release { hand: 0 });
            } else {
                send(PointerEvent::Wheel { ray, steps: -sign });
            }
            assert!(pos.value(id).ok_or("no trim")? * f64::from(sign) > 0.);
        }
    }
    Ok(())
}
