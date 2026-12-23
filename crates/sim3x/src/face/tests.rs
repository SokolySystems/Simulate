//! The face under a finger.

use super::*;
use crate::unit::Key;
use sim3x_avionics::suite::afcs::Lateral;

const NOW: Duration = Duration::from_secs(10);

fn face() -> Face {
    Face::new(Faces::load().unwrap())
}

fn knob_input(worked: Option<Worked>) -> Option<(Knob, KnobRing, i32)> {
    match worked? {
        Worked::Display(UnitInput::Turn {
            knob,
            ring,
            detents,
        }) => Some((knob, ring, detents)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_glass_is_touched_where_the_finger_is() {
    let mut face = face();
    let at = pt(SCREEN.x + 100.0, SCREEN.y + 50.0);
    let touch = |phase, at| {
        Some(Worked::Display(UnitInput::Touch {
            finger: 7,
            phase,
            at,
        }))
    };
    let down = face.finger(7, TouchPhase::Down, at, NOW);
    assert_eq!(down, touch(TouchPhase::Down, pt(100.0, 50.0)));
    let off = face.finger(7, TouchPhase::Move, pt(at.x, 0.0), NOW);
    assert_eq!(off, touch(TouchPhase::Move, pt(100.0, 0.0)));
    let up = face.finger(7, TouchPhase::Up, pt(at.x, 0.0), NOW);
    assert_eq!(up, touch(TouchPhase::Up, pt(100.0, 0.0)));
}

#[test]
fn a_finger_turns_the_ring_it_took_hold_of() {
    for (ring, radius) in [(KnobRing::Outer, 55.0), (KnobRing::Inner, 25.0)] {
        let mut face = face();
        let centre = knob_centre(Knob::Right);
        let on = |turn: f32| sim_glass::polar(centre, radius, turn * std::f32::consts::TAU);
        assert_eq!(face.finger(1, TouchPhase::Down, on(0.0), NOW), None);
        let mut turned = 0;
        for step in 1..=50_u8 {
            let at = on(f32::from(step) / 100.0 + 0.001);
            if let Some((knob, of, detents)) = knob_input(face.finger(1, TouchPhase::Move, at, NOW))
            {
                assert_eq!((knob, of), (Knob::Right, ring));
                turned += detents;
            }
        }
        assert_eq!(turned, 12, "half a turn of {ring:?}");
        assert_eq!(face.finger(1, TouchPhase::Up, on(0.5), NOW), None);
    }
}

#[test]
fn a_tap_presses_a_knob_and_the_wheel_of_a_mouse_turns_it() {
    let mut face = face();
    let centre = knob_centre(Knob::Left);
    face.finger(1, TouchPhase::Down, centre, NOW);
    assert_eq!(
        face.finger(1, TouchPhase::Up, centre, NOW),
        Some(Worked::Display(UnitInput::Press(Knob::Left)))
    );
    assert_eq!(
        knob_input(face.scroll(pt(centre.x, centre.y - 50.0), -2)),
        Some((Knob::Left, KnobRing::Outer, -2))
    );
}

#[test]
fn a_key_is_pressed_once_or_held() {
    let mut face = face();
    let (_, _, x) = layout::KEYS[3];
    let at = layout::key_rect(x).centre();
    face.finger(1, TouchPhase::Down, at, NOW);
    assert_eq!(face.held(NOW), None);
    assert_eq!(
        face.finger(1, TouchPhase::Up, at, NOW),
        Some(Worked::Display(UnitInput::Key(Key::Back)))
    );
    face.finger(1, TouchPhase::Down, at, NOW);
    let later = NOW + HOLD;
    let held = Some(Worked::Display(UnitInput::HoldKey(Key::Back)));
    assert_eq!(face.held(later), held);
    assert_eq!(face.held(later), None, "it is held once");
    assert_eq!(face.finger(1, TouchPhase::Up, at, later), None);
    face.finger(1, TouchPhase::Down, at, NOW);
    let beside = pt(at.x, at.y - 60.0);
    assert_eq!(face.finger(1, TouchPhase::Up, beside, NOW), None);
}

#[test]
fn the_controller_gives_its_buttons_and_the_disconnect_button_both_ways() {
    let mut face = face();
    for (key, _, left) in layout::MODE_KEYS {
        let at = layout::mode_key_rect(left).centre();
        assert_eq!(face.finger(1, TouchPhase::Down, at, NOW), None);
        assert_eq!(
            face.finger(1, TouchPhase::Up, at, NOW),
            Some(Worked::Autopilot(key))
        );
    }
    for (selector, _, centre) in layout::SELECTORS {
        let on = |turn: f32| sim_glass::polar(centre, 28.0, turn * std::f32::consts::TAU);
        assert_eq!(face.finger(1, TouchPhase::Down, on(0.0), NOW), None);
        let turned = face.finger(1, TouchPhase::Move, on(0.126), NOW);
        assert_eq!(turned, Some(Worked::Select(selector.turned(3))));
        assert_eq!(face.finger(1, TouchPhase::Up, on(0.126), NOW), None);
        face.finger(1, TouchPhase::Down, centre, NOW);
        let pressed = face.finger(1, TouchPhase::Up, centre, NOW);
        assert_eq!(pressed, Some(Worked::Select(selector.pressed())));
    }
    let red = layout::DISCONNECT.centre();
    let down = face.finger(1, TouchPhase::Down, red, NOW);
    assert_eq!(down, Some(Worked::Disconnect(true)));
    let up = face.finger(1, TouchPhase::Cancel, red, NOW);
    assert_eq!(up, Some(Worked::Disconnect(false)));
    for (toward, _, half) in layout::TRIM {
        let down = face.finger(1, TouchPhase::Down, half.centre(), NOW);
        assert_eq!(down, Some(Worked::Trim(toward)));
        let up = face.finger(1, TouchPhase::Up, red, NOW);
        assert_eq!(up, Some(Worked::Trim(0)));
    }
}

#[test]
fn it_is_drawn_again_only_when_it_looks_different() {
    let mut face = face();
    let mut afcs = Afcs::default();
    assert!(face.draw(&afcs).unwrap().is_some());
    assert!(face.draw(&afcs).unwrap().is_none());
    afcs.engaged = true;
    assert!(face.draw(&afcs).unwrap().is_some(), "a light came on");
    face.scroll(knob_centre(Knob::Left), 1);
    assert!(face.draw(&afcs).unwrap().is_some(), "a knob turned");
}

#[test]
fn the_course_light_is_on_for_every_course() {
    let face = face();
    let nav = layout::MODE_KEYS
        .iter()
        .position(|(key, _, _)| *key == AfcsKey::Nav)
        .unwrap();
    let mut afcs = Afcs::default();
    afcs.director = true;
    let mut light = |lateral| {
        afcs.lateral = lateral;
        Look::of(&face, &afcs).lit(nav)
    };
    for course in [
        Lateral::Gps,
        Lateral::Vor,
        Lateral::Localizer,
        Lateral::BackCourse,
    ] {
        assert!(light(course), "{course:?}");
    }
    assert!(!light(Lateral::Heading));
}

#[test]
fn nothing_on_the_face_lies_on_anything_else() {
    let mut places: Vec<sim_glass::Rect> = vec![SCREEN, layout::WHEEL, layout::DISCONNECT];
    places.extend(layout::KEYS.map(|(_, _, x)| layout::key_rect(x)));
    places.extend(layout::MODE_KEYS.map(|(_, _, left)| layout::mode_key_rect(left)));
    places.extend(layout::TRIM.map(|(_, _, half)| half));
    let selector = layout::SELECTOR_RADIUS * 2.0;
    let selectors = layout::SELECTORS.map(|(_, _, at)| at);
    places.extend(selectors.map(|at| sim_glass::Rect::centred(at, selector, selector)));
    for knob in [Knob::Left, Knob::Right] {
        let across = layout::OUTER_RADIUS * 2.0;
        places.push(sim_glass::Rect::centred(knob_centre(knob), across, across));
    }
    for (index, a) in places.iter().enumerate() {
        assert!(a.x >= 0.0 && a.right() <= 1_360.0 && a.bottom() <= 1_068.0);
        for b in places.iter().skip(index + 1) {
            let apart =
                a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
            assert!(apart, "{a:?} on {b:?}");
        }
    }
}
