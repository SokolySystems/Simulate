//! The switches on the pilot's wheel, which goes with the flight controls.

use sim_core::{CockpitControls, ControlWork};
use sim_maplibre::{PartRole, SlotCameraRole};

use super::*;

const WHEEL: &str = "/C172/Cabin/Controls/Pilot/";
/// How far down the pilot looks to have the wheel in the window at both stops of the column.
const AT_THE_WHEEL_DEG: f64 = 40.0;
/// The switches, each with the part that is seen of it, and which half of that from fore to aft.
const ON_THE_WHEEL: [(&str, &str, Option<bool>); 3] = [
    ("yoke.disconnect", "Red", None),
    ("yoke.trim_down", "Charcoal", Some(true)),
    ("yoke.trim_up", "Charcoal", Some(false)),
];
/// The column and the wheel: at neutral, on the way, from stop to stop, and both together.
const FLOWN: [[f64; 2]; 8] = [
    [0.0, 0.0],
    [0.6, 0.45],
    [0.0, -1.0],
    [0.0, 1.0],
    [-1.0, 0.0],
    [1.0, 0.0],
    [1.0, -1.0],
    [-1.0, 1.0],
];

/// N642SP with avionics that have buttons on the yoke, and the pilot holding column and wheel.
fn held_at(flown: [f64; 2]) -> Flight {
    with_buttons(&["disconnect", "trim_up", "trim_down", "go_around"], flown)
}

/// The same with avionics that have these `buttons` alone.
fn with_buttons(buttons: &[&str], [pitch, roll]: [f64; 2]) -> Flight {
    let mut flight = Flight::new().unwrap();
    let key = |name: &&str| PanelControl::key("yoke", name, name);
    let keys = buttons.iter().map(key).collect();
    let maker = TwoAxisMaker::for_livery("n642sp").with_controls(keys);
    flight.equip(vec![Rc::new(maker)]).unwrap();
    flight.select_livery("c172s", "n642sp").unwrap();
    flight.restart().unwrap();
    fly(&mut flight, [pitch, roll]);
    let CockpitControls {
        pitch_norm,
        roll_norm,
        ..
    } = flight.display_articulation().cockpit;
    assert_eq!([pitch_norm, roll_norm], [pitch, roll]);
    flight
}

fn fly(flight: &mut Flight, [pitch, roll]: [f64; 2]) {
    let held = ControlInputs {
        pitch,
        roll,
        ..ControlInputs::default()
    };
    let ran = flight.advance_by(0.1, held, SimTimeScale::RealTime);
    ran.unwrap();
}

/// Where the middle of a part of the wheel, or of its fore or aft half, is drawn.
fn drawn_at(flight: &Flight, model: &UsdAircraftAsset, name: &str, fore: Option<bool>) -> DVec3 {
    let path = format!("{WHEEL}{name}");
    let art = flight.display_articulation();
    let draws = model.evaluate_draws(&art, SlotCameraRole::CockpitInterior);
    let mut draws = draws.iter();
    let draw = draws.find(|draw| model.parts()[draw.part_index].prim_path == path);
    let draw = draw.unwrap_or_else(|| panic!("{path} is not drawn"));
    let part = &model.parts()[draw.part_index];
    let corners = part.vertices.iter().map(|vertex| vertex.position);
    let corners: Vec<_> = corners.map(|at| Vec3::from(at).as_dvec3()).collect();
    let middle = |of: &[DVec3]| {
        let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (low, high) = of.iter().fold(none, |(a, b), at| (a.min(*at), b.max(*at)));
        (low + high) / 2.0
    };
    let whole = middle(&corners);
    let half: Vec<_> = corners
        .into_iter()
        .filter(|at| fore.is_none_or(|fore| (at.y > whole.y) == fore))
        .collect();
    draw.part_to_aircraft.transform_point3(middle(&half))
}

/// The line of sight through the pixel in which the pilot sees the point `at` of the aircraft.
fn sight_of(flight: &Flight, at: DVec3) -> Ray {
    let mut look = LookOffset::default();
    look.nudge(0.0, -AT_THE_WHEEL_DEG.to_radians());
    let camera = flight.cockpit_camera(&look).unwrap();
    let pixel = sim_cockpit_3d::screen_from_point(&camera, at, WINDOW);
    let pixel = pixel.unwrap_or_else(|| panic!("{at} is outside of the window"));
    flight.cockpit_ray(&look, pixel, WINDOW).unwrap()
}

/// The control that a hand finds along `ray`.
fn found(flight: &Flight, ray: Ray, hides_the_yoke: bool) -> Option<String> {
    let (cockpit, positions) = flight.cockpit_3d_state().unwrap();
    let mut poses = PoseBuffer::default();
    flight.pose_cockpit(&positions, hides_the_yoke, &mut poses);
    let scene = flight.cockpit_3d_scene().unwrap();
    let hit = scene.pick(ray, &positions, &poses)?;
    Some(cockpit.control(hit.control).unwrap().id.clone())
}

#[test]
fn a_click_on_each_switch_of_the_wheel_holds_it_wherever_the_wheel_is_flown() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    for flown in FLOWN {
        let mut flight = held_at(flown);
        assert_eq!(flight.unplaced_controls(), Vec::<String>::new());
        for (name, part, fore) in ON_THE_WHEEL {
            let ray = sight_of(&flight, drawn_at(&flight, &model, part, fore));
            let id = flight.control_called(name).unwrap();
            let mut hand = PointerSession::default();
            for (event, stands) in [
                (PointerEvent::Press { hand: 0, ray }, 1),
                (PointerEvent::Release { hand: 0 }, 0),
            ] {
                hands_on(&mut flight, &mut hand, event);
                for _ in 0..3 {
                    fly(&mut flight, flown);
                    let at = flight.standing(id).unwrap().at;
                    assert_eq!(at, Place::Detent(stands), "{name} at {flown:?}");
                }
            }
        }
    }
}

#[test]
fn a_switch_is_held_while_the_wheel_is_flown_from_stop_to_stop() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    for (name, part, fore) in ON_THE_WHEEL {
        let mut flight = held_at([0.0, 0.0]);
        let ray = sight_of(&flight, drawn_at(&flight, &model, part, fore));
        let id = flight.control_called(name).unwrap();
        let mut hand = PointerSession::default();
        hands_on(&mut flight, &mut hand, PointerEvent::Press { hand: 0, ray });
        for flown in FLOWN {
            fly(&mut flight, flown);
            let now = flight.now();
            hand.update(now);
            let (cockpit, positions) = flight.cockpit_3d_state().unwrap();
            for action in hand.stay(now, cockpit, &positions) {
                assert!(flight.work(action), "{action:?}");
            }
            let at = flight.standing(id).unwrap().at;
            assert_eq!(at, Place::Detent(1), "{name} at {flown:?}");
        }
        hands_on(&mut flight, &mut hand, PointerEvent::Release { hand: 0 });
        fly(&mut flight, [0.0, 0.0]);
        let at = flight.standing(id).unwrap().at;
        assert_eq!(at, Place::Detent(0), "{name}");
    }
}

/// How the scene moves the part `path` from its place at rest, with `held` pressed or nothing.
fn posed(flight: &Flight, path: &str, held: Option<&str>) -> DMat4 {
    let (cockpit, positions) = flight.cockpit_3d_state().unwrap();
    let mut positions = positions.into_owned();
    if let Some(id) = held.and_then(|name| cockpit.find(name)) {
        let press = ControlWork::ToDetent(1);
        cockpit.work(&mut positions, id, press).unwrap();
    }
    let mut poses = PoseBuffer::default();
    flight.pose_cockpit(&positions, false, &mut poses);
    let part = flight.cockpit_3d_scene().unwrap().prim_index(path);
    poses.prim_transform(part.unwrap()).unwrap()
}

#[test]
fn a_part_of_the_wheel_moves_with_it_and_with_the_press() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    let neutral = held_at([0.0, 0.0]);
    for flown in FLOWN {
        let flight = held_at(flown);
        // The joints of the model, without the shake of the engine that is drawn on top.
        let mut art = flight.display_articulation();
        art.engine_vibration_rad = [0.0; 3];
        let draws = model.evaluate_draws(&art, SlotCameraRole::CockpitInterior);
        for (name, part, _) in ON_THE_WHEEL {
            let path = format!("{WHEEL}{part}");
            let mut draws = draws.iter();
            let draw = draws.find(|draw| model.parts()[draw.part_index].prim_path == path);
            let draw = draw.unwrap();
            let part = &model.parts()[draw.part_index];
            let wheel = draw.part_to_aircraft * part.rest_to_aircraft.inverse();
            for held in [None, Some(name)] {
                let press = posed(&neutral, &path, held);
                assert_eq!(press == DMat4::IDENTITY, held.is_none(), "{name}");
                let (wanted, is) = (wheel * press, posed(&flight, &path, held));
                let off = part.vertices.iter().map(|vertex| {
                    let at = Vec3::from(vertex.position).as_dvec3();
                    let at = part.rest_to_aircraft.transform_point3(at);
                    (wanted.transform_point3(at) - is.transform_point3(at)).length()
                });
                let off = off.fold(0.0, f64::max);
                assert!(off < 1e-5, "{path}, {held:?} held at {flown:?}: {off} m");
            }
        }
    }
}

/// Avionics may have none of the switches, or one end of the paddles alone.
#[test]
fn a_switch_that_the_avionics_lack_goes_with_the_wheel_all_the_same() {
    let flown = [0.6, 0.45];
    let paddles = ["HardRubber", "Charcoal", "PaddleInk"].map(|part| format!("{WHEEL}{part}"));
    let bare = with_buttons(&[], flown);
    let scene = bare.cockpit_3d_scene().unwrap();
    for path in paddles.iter().chain([&format!("{WHEEL}Red")]) {
        // The joints of the model move what the scene says nothing of.
        assert_eq!(scene.prim_index(path), None, "{path}");
    }
    let all = held_at(flown);
    for one in ["trim_up", "trim_down"] {
        let flight = with_buttons(&[one], flown);
        for path in &paddles {
            let (is, wanted) = (posed(&flight, path, None), posed(&all, path, None));
            assert!(is.abs_diff_eq(wanted, 1e-12), "{path}, {one}");
        }
    }
}

/// The view that hides the yoke leaves out the parts that are marked as flight controls.
#[test]
fn a_switch_of_the_wheel_is_hidden_with_it() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    for (_, name, _) in ON_THE_WHEEL
        .into_iter()
        .chain([("", "HardRubber", None), ("", "PaddleInk", None)])
    {
        let path = format!("{WHEEL}{name}");
        let part = model.parts().iter().find(|part| part.prim_path == path);
        assert_eq!(part.unwrap().role, PartRole::CockpitControl, "{path}");
    }
}

#[test]
fn with_the_yoke_out_of_view_a_click_reaches_the_panel_behind_it() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    let mut behind = Vec::new();
    for flown in FLOWN {
        let flight = held_at(flown);
        for (name, part, fore) in ON_THE_WHEEL {
            let ray = sight_of(&flight, drawn_at(&flight, &model, part, fore));
            assert_eq!(found(&flight, ray, false).as_deref(), Some(name));
            behind.extend(found(&flight, ray, true));
        }
    }
    assert!(!behind.is_empty());
    let of_the_wheel = |name: &String| ON_THE_WHEEL.iter().any(|(own, ..)| own == name);
    assert!(!behind.iter().any(of_the_wheel), "{behind:?}");
}

#[test]
fn both_trim_caps_work_across_the_printed_face_even_at_full_roll()
-> Result<(), Box<dyn std::error::Error>> {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp)?;
    let path = format!("{WHEEL}Charcoal");
    let ink = format!("{WHEEL}PaddleInk");
    let neutral = held_at([0., 0.]);
    // Measure on both halves of the painted rocker. The top is inclined
    // relative to the column, so a ray into the body can hit the other end.
    let right = DVec3::new(0.9265, -0.1817, -0.3295).normalize();
    let forward = DVec3::new(0.3365, 0.7921, 0.5092).normalize();
    let normal = right.cross(forward).normalize();
    let centre = drawn_at(&neutral, &model, "Charcoal", None) + 0.00015 * normal;
    for flown in FLOWN {
        let flight = held_at(flown);
        let moved = posed(&flight, &path, None);
        for (id, end) in [("yoke.trim_down", 1.), ("yoke.trim_up", -1.)] {
            let turned = posed(&flight, &path, Some(id));
            assert!(turned.abs_diff_eq(posed(&flight, &ink, Some(id)), 1e-10));
            for side in [-1., 1.] {
                let mark = centre + 0.00568 * side * right + 0.0024 * end * forward;
                let at = moved.transform_point3(mark);
                let ray = sight_of(&flight, at);
                assert_eq!(
                    found(&flight, ray, false).as_deref(),
                    Some(id),
                    "{flown:?}, {side}"
                );
                assert_ne!(found(&flight, ray, true).as_deref(), Some(id));
                let pressed = turned.transform_point3(mark) - at;
                assert!(
                    pressed.dot(moved.transform_vector3(normal)) < -0.0002,
                    "{id}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn the_button_for_a_go_around_is_on_the_panel() {
    let model = UsdAircraftAsset::builtin(BuiltinAirframe::N642sp).unwrap();
    let flight = held_at([0.0, 0.0]);
    let cap = "/C172/Cabin/InstrumentPanel/Surround/GoAroundCap";
    let cap = model.parts().iter().find(|part| part.prim_path == cap);
    let cap = cap.unwrap();
    let first = Vec3::from(cap.vertices[0].position).as_dvec3();
    let ray = sight_of(&flight, cap.rest_to_aircraft.transform_point3(first));
    for hidden in [false, true] {
        let name = found(&flight, ray, hidden);
        assert_eq!(name.as_deref(), Some("yoke.go_around"));
    }
}
