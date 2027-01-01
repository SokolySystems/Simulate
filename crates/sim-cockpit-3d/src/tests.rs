use glam::DVec3;
use sim_aircraft_systems::{
    Cockpit, Control, ControlKind, Detent, Guard, GuardKind, Keeps, Mark, Panel, Place, Positions,
    Travel,
};
use sim_core::{ControlWork, CrewAction, SimInstant};

use crate::{
    Cockpit3dError, CockpitScene, HitTarget, PointerEvent, PointerSession, PoseBuffer, Ray,
};

mod ahead;
mod carriers;
mod contacts;
mod endless;
mod flight;
mod glass;
mod guards;
mod hands;
mod lamps;
mod picking;
mod push;
mod travel;
mod wiring;

fn det(name: &str, springs_back: bool) -> Detent {
    Detent {
        name: name.to_owned(),
        springs_back,
    }
}

fn ctrl(id: &str, kind: ControlKind, travel: Travel, guard: Option<Guard>) -> Control {
    Control {
        id: id.to_owned(),
        label: id.to_owned(),
        kind,
        travel,
        guard,
        lamps: Vec::new(),
        role: None,
        source: "test".to_owned(),
    }
}

fn detents_2(a: &str, b: &str, b_mom: bool, rest: u8) -> Travel {
    Travel::Detents {
        places: vec![det(a, false), det(b, b_mom)],
        rest,
    }
}

fn mark(name: &str, at: f64, catch: f64) -> Mark {
    Mark {
        name: name.to_owned(),
        at,
        catch,
    }
}

fn guard_of(kind: GuardKind, shuts_to_rest: bool) -> Option<Guard> {
    Some(Guard {
        kind,
        keeps: Keeps::Every,
        shuts_to_rest,
    })
}

fn range_of(least: f64, most: f64, unit: &str, marks: Vec<Mark>) -> Travel {
    Travel::Range {
        least,
        most,
        unit: unit.to_owned(),
        marks,
    }
}

fn sample_cockpit() -> Cockpit {
    let dim = range_of(
        0.0,
        100.0,
        "pct",
        vec![mark("LOW", 20.0, 3.0), mark("HIGH", 80.0, 3.0)],
    );
    let lev = range_of(
        0.0,
        1.0,
        "norm",
        vec![mark("IDLE", 0.0, 0.05), mark("MAX", 1.0, 0.05)],
    );
    let rot = Travel::Detents {
        places: vec![det("OFF", false), det("AUTO", false), det("ON", false)],
        rest: 0,
    };
    let cover = guard_of(GuardKind::Cover, true);
    let pull = guard_of(GuardKind::Pull, false);
    let controls = vec![
        ctrl(
            "sw.guarded",
            ControlKind::Toggle,
            detents_2("OFF", "ON", false, 0),
            cover,
        ),
        ctrl(
            "cb.one",
            ControlKind::Breaker,
            detents_2("IN", "OUT", false, 0),
            None,
        ),
        ctrl(
            "btn.test",
            ControlKind::Button,
            detents_2("OFF", "PUSH", true, 0),
            None,
        ),
        ctrl("rot.mode", ControlKind::Rotary, rot, None),
        ctrl("knob.dim", ControlKind::Knob, dim, None),
        ctrl(
            "hdl.gear",
            ControlKind::Handle,
            detents_2("UP", "DOWN", false, 1),
            pull,
        ),
        ctrl("lev.main", ControlKind::Lever, lev, None),
        ctrl(
            "btn.carried",
            ControlKind::Button,
            detents_2("OFF", "PUSH", true, 0),
            None,
        ),
    ];
    Cockpit {
        panels: vec![Panel {
            id: "main".to_owned(),
            title: "Main".to_owned(),
            controls,
            indicators: Vec::new(),
        }],
    }
}

fn sample_manifest() -> &'static str {
    r#"{"schema_version":1,"controls":[
      {"id":"sw.guarded","prims":{"moving":["/Root/Sw/Bat"],"follow":["/Root/Sw/Tip"]},
       "touch":[{"prims":["/Root/Sw/Bat"],"centre":[0.0,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}],
       "motion":[{"type":"turn","origin":[0.0,1.01,0.0],"axis":[1,0,0],"travel":{"OFF":0.0,"ON":0.5}}],
       "guard":{"kind":"cover","prims":["/Root/Sw/Cover"],
         "motion":{"type":"turn","origin":[0.0,1.0,0.02],"axis":[1,0,0],"travel":{"shut":0.0,"open":-1.5707963267948966}},
         "touch":{"prims":["/Root/Sw/Cover"],"centre":[0.0,0.99,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.015,0.005,0.015]}}},
      {"id":"cb.one","prims":{"moving":["/Root/Cb/Cap"],"follow":[]},
       "touch":[{"prims":["/Root/Cb/Cap"],"centre":[0.2,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}],
       "motion":[{"type":"slide","origin":[0.2,1.0,0.0],"axis":[0,-1,0],"travel":{"IN":0.0,"OUT":0.015}}]},
      {"id":"btn.test","prims":{"moving":["/Root/Btn/Cap"],"follow":[]},
       "touch":[{"prims":["/Root/Btn/Cap"],"centre":[0.4,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}],
       "motion":[{"type":"slide","origin":[0.4,1.0,0.0],"axis":[0,1,0],"travel":{"OFF":0.0,"PUSH":0.005}}]},
      {"id":"rot.mode","prims":{"moving":["/Root/Rot/Knob"],"follow":["/Root/Rot/Ptr"]},
       "touch":[{"prims":["/Root/Rot/Knob"],"centre":[0.6,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.015,0.015,0.015]}],
       "motion":[{"type":"turn","origin":[0.6,1.0,0.0],"axis":[0,1,0],"travel":{"OFF":0.0,"AUTO":0.5,"ON":1.0}}]},
      {"id":"knob.dim","prims":{"moving":["/Root/Dim/Knob"],"follow":[]},
       "touch":[{"prims":["/Root/Dim/Knob"],"centre":[0.8,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.015,0.015,0.015]}],
       "motion":[{"type":"turn","origin":[0.8,1.0,0.0],"axis":[0,1,0],"travel":{"least":0.0,"most":3.0}}]},
      {"id":"hdl.gear","prims":{"moving":["/Root/Gear/Handle"],"follow":[]},
       "touch":[{"prims":["/Root/Gear/Handle"],"centre":[1.0,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.02,0.02,0.03]}],
       "motion":[{"type":"turn","origin":[1.0,1.02,0.0],"axis":[1,0,0],"travel":{"UP":-0.7,"DOWN":0.0}}],
       "guard":{"kind":"pull","prims":["/Root/Gear/Handle"],
         "motion":{"type":"slide","origin":[1.0,1.0,0.0],"axis":[0,-1,0],"travel":{"latched":0.0,"pulled":0.02}},
         "touch":{"prims":["/Root/Gear/Handle"],"centre":[1.0,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.02,0.02,0.03]}}},
      {"id":"lev.main","prims":{"moving":["/Root/Lev/Arm"],"follow":[]},
       "touch":[{"prims":["/Root/Lev/Arm"],"centre":[1.4,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.04,0.04,0.04]}],
       "motion":[{"type":"slide","origin":[1.4,1.0,0.0],"axis":[0,1,0],"travel":{"IDLE":0.0,"MAX":0.2}}]},
      {"id":"btn.carried","prims":{"moving":["/Root/Lev/Sub"],"follow":[]},
       "touch":[{"prims":["/Root/Lev/Sub"],"centre":[1.4,1.0,0.0],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}],
       "motion":[{"type":"slide","origin":[1.4,1.0,0.0],"axis":[0,0,1],"travel":{"OFF":0.0,"PUSH":0.005}}],
       "carried_by":["lev.main"]}
    ]}"#
}

fn apply_all(cockpit: &Cockpit, pos: &mut Positions, actions: &[CrewAction]) {
    for action in actions {
        cockpit.carry_out(pos, action).unwrap();
    }
}

fn ray_to(x: f64, y: f64, z: f64) -> Ray {
    Ray {
        origin: DVec3::new(x, 0.0, z),
        direction: DVec3::new(0.0, y, 0.0),
    }
}

#[test]
fn loads_eight_control_cockpit_and_reuses_pose_buffer() {
    let cockpit = sample_cockpit();
    let scene = CockpitScene::from_json(sample_manifest(), &cockpit).unwrap();
    assert_eq!(scene.control_count(), 8);
    assert!(scene.prim_index("/Root/Sw/Tip").is_some());
    assert!(scene.prim_index("/Root/Sw/Cover").is_some());

    let pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    let ptr_before = poses.prim_transforms().as_ptr();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    assert_eq!(poses.prim_transforms().as_ptr(), ptr_before);
}

#[test]
fn closed_cover_blocks_switch_and_open_cover_exposes_it() {
    let cockpit = sample_cockpit();
    let scene = CockpitScene::from_json(sample_manifest(), &cockpit).unwrap();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    let sw_id = cockpit.find("sw.guarded").unwrap();

    let hit = scene.pick(ray_to(0.0, 1.0, 0.0), &pos, &poses).unwrap();
    assert_eq!(hit.control, sw_id);
    assert_eq!(hit.target, HitTarget::Guard);

    let mut session = PointerSession::default();
    let press = session.handle(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.0, 1.0, 0.0),
        },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    let release = session.handle(
        PointerEvent::Release { hand: 0 },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &press);
    apply_all(&cockpit, &mut pos, &release);
    assert!(pos.standing(sw_id).unwrap().guard_open);

    scene.evaluate(&pos, &Default::default(), &mut poses);
    let hit_open = scene.pick(ray_to(0.0, 1.0, 0.0), &pos, &poses).unwrap();
    assert_eq!(hit_open.control, sw_id);
    assert_eq!(hit_open.target, HitTarget::Control);

    let toggle_press = session.handle(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.0, 1.0, 0.0),
        },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    let toggle_rel = session.handle(
        PointerEvent::Release { hand: 0 },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &toggle_press);
    apply_all(&cockpit, &mut pos, &toggle_rel);
    assert_eq!(pos.detent(sw_id), Some(1));
}

#[test]
fn moved_carrier_moves_child_and_nested_box_wins() {
    let cockpit = sample_cockpit();
    let scene = CockpitScene::from_json(sample_manifest(), &cockpit).unwrap();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    let lev_id = cockpit.find("lev.main").unwrap();
    let sub_id = cockpit.find("btn.carried").unwrap();

    scene.evaluate(&pos, &Default::default(), &mut poses);
    let nested = scene.pick(ray_to(1.4, 1.0, 0.0), &pos, &poses).unwrap();
    assert_eq!(nested.control, sub_id);

    cockpit
        .work(&mut pos, lev_id, ControlWork::To(1.0))
        .unwrap();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    let sub_idx = scene.prim_index("/Root/Lev/Sub").unwrap();
    let moved_y = poses.prim_transform(sub_idx).unwrap().w_axis.y;
    assert!((moved_y - 0.2).abs() < 1e-9);

    let miss_old = scene.pick(
        Ray {
            origin: DVec3::new(1.4, 1.0, 0.5),
            direction: DVec3::new(0.0, 0.0, -1.0),
        },
        &pos,
        &poses,
    );
    assert!(miss_old.is_none());

    let hit_new = scene
        .pick(
            Ray {
                origin: DVec3::new(1.4, 1.2, 0.5),
                direction: DVec3::new(0.0, 0.0, -1.0),
            },
            &pos,
            &poses,
        )
        .unwrap();
    assert_eq!(hit_new.control, sub_id);
}

#[test]
fn breaker_momentary_rotary_range_and_pull_handle_gestures() {
    let cockpit = sample_cockpit();
    let scene = CockpitScene::from_json(sample_manifest(), &cockpit).unwrap();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    let mut session = PointerSession::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);

    // Pushed breaker toggles IN -> OUT -> IN.
    let cb = cockpit.find("cb.one").unwrap();
    let a = session.handle(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.2, 1.0, 0.0),
        },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &a);
    let a = session.handle(
        PointerEvent::Release { hand: 0 },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &a);
    assert_eq!(pos.detent(cb), Some(1));

    // Momentary button holds on press and returns on release.
    let btn = cockpit.find("btn.test").unwrap();
    let a = session.handle(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.4, 1.0, 0.0),
        },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &a);
    assert_eq!(pos.detent(btn), Some(1));
    let a = session.handle(
        PointerEvent::Release { hand: 0 },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &a);
    assert_eq!(pos.detent(btn), Some(0));

    // 3-position rotary clicks and wheels.
    let rot = cockpit.find("rot.mode").unwrap();
    let a = session.handle(
        PointerEvent::Wheel {
            ray: ray_to(0.6, 1.0, 0.0),
            steps: 2,
        },
        SimInstant::START,
        &cockpit,
        &scene,
        &pos,
        &poses,
    );
    apply_all(&cockpit, &mut pos, &a);
    assert_eq!(pos.detent(rot), Some(2));
}

#[test]
fn range_knob_and_pull_handle_gestures_and_cancel() {
    let cockpit = sample_cockpit();
    let scene = CockpitScene::from_json(sample_manifest(), &cockpit).unwrap();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    let mut session = PointerSession::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    let mut send = |ev, pos: &mut Positions| {
        let a = session.handle(ev, SimInstant::START, &cockpit, &scene, pos, &poses);
        apply_all(&cockpit, pos, &a);
    };

    // Range knob drags with mark catch.
    let knob = cockpit.find("knob.dim").unwrap();
    send(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.8, 1.0, 0.0),
        },
        &mut pos,
    );
    send(
        PointerEvent::Drag {
            hand: 0,
            delta_px: [30.0, 0.0],
        },
        &mut pos,
    );
    send(PointerEvent::Release { hand: 0 }, &mut pos);
    assert!((pos.value(knob).unwrap() - 20.0).abs() < 1e-9);

    // Pull-and-turn handle: open pull guard explicitly (one-mouse sticky mode), then work.
    let hdl = cockpit.find("hdl.gear").unwrap();
    send(
        PointerEvent::GuardPress {
            hand: 0,
            ray: ray_to(1.0, 1.0, 0.0),
        },
        &mut pos,
    );
    send(PointerEvent::Release { hand: 0 }, &mut pos);
    assert!(pos.standing(hdl).unwrap().guard_open);
    send(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(1.0, 1.0, 0.0),
        },
        &mut pos,
    );
    send(PointerEvent::Release { hand: 0 }, &mut pos);
    assert_eq!(pos.detent(hdl), Some(0));
    assert!(!pos.standing(hdl).unwrap().guard_open);
    assert_eq!(pos.standing(hdl).unwrap().at, Place::Detent(0));

    // Cancelling a held momentary button releases it cleanly.
    let btn = cockpit.find("btn.test").unwrap();
    send(
        PointerEvent::Press {
            hand: 0,
            ray: ray_to(0.4, 1.0, 0.0),
        },
        &mut pos,
    );
    assert!(session.is_holding());
    assert_eq!(pos.detent(btn), Some(1));
    let cancelled = session.cancel(&cockpit);
    apply_all(&cockpit, &mut pos, &cancelled);
    assert!(!session.is_holding());
    assert_eq!(pos.detent(btn), Some(0));
}

#[test]
fn validation_rejects_bad_schema_unknown_control_and_cycle() {
    let cockpit = sample_cockpit();
    assert!(matches!(
        CockpitScene::from_json(r#"{"schema_version": 2, "controls": []}"#, &cockpit),
        Err(Cockpit3dError::UnsupportedSchema(2))
    ));
    assert!(matches!(
        CockpitScene::from_json(
            r#"{"schema_version": 1, "controls": [{"id": "missing.one"}]}"#,
            &cockpit
        ),
        Err(Cockpit3dError::UnknownControl(_))
    ));
    let cycle = r#"{
      "schema_version": 1,
      "controls": [
        {"id": "cb.one", "carried_by": ["btn.test"]},
        {"id": "btn.test", "carried_by": ["cb.one"]}
      ]
    }"#;
    assert!(matches!(
        CockpitScene::from_json(cycle, &cockpit),
        Err(Cockpit3dError::CarrierCycle(_))
    ));
    let dup = r#"{
      "schema_version": 1,
      "controls": [{"id": "cb.one"}, {"id": "cb.one"}]
    }"#;
    assert!(matches!(
        CockpitScene::from_json(dup, &cockpit),
        Err(Cockpit3dError::DuplicateControl(_))
    ));
}
