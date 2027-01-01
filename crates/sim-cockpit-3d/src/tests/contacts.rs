//! One thumb on a split rocker when the systems panel has both contact signals.
use super::*;

const FILE: &str = r#"{
 "schema_version":1, "controls":[{"id":"deck","avionics":true}],
 "fittings":[{"id":"trim","panel":"main","fallback_for":["deck"],
    "pair":{"button":"btn.test","places":["nose down","nose up"]},
    "touch":[
      {"centre":[0,1,0.1],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]},
      {"centre":[0,1,-0.1],"axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}]}]
}"#;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn panel(deck: bool) -> Cockpit {
    let mut cockpit = sample_cockpit();
    let travel = Travel::Detents {
        places: vec![
            det("neutral", false),
            det("nose up", true),
            det("nose down", true),
        ],
        rest: 0,
    };
    if let Some(p) = cockpit.panels.first_mut() {
        p.controls
            .push(ctrl("trim", ControlKind::Rotary, travel, None));
        if deck {
            p.controls.push(ctrl(
                "deck",
                ControlKind::Button,
                detents_2("out", "in", true, 0),
                None,
            ));
        }
    }
    cockpit
}

#[test]
fn closes_both_and_lets_go_of_both_even_on_focus_loss() -> Result {
    let cockpit = panel(false);
    let scene = CockpitScene::from_json(FILE, &cockpit)?;
    let arm = cockpit.find("btn.test").ok_or("arm")?;
    let switch = cockpit.find("trim").ok_or("switch")?;
    assert!(scene.reaches(switch) && scene.reaches(arm));
    let mut hands = PointerSession::default();
    let mut pos = cockpit.at_rest();
    let mut poses = PoseBuffer::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    for (z, detent) in [(-0.1, 1), (0.1, 2)] {
        let press = |hand, z| PointerEvent::Press {
            hand,
            ray: ray_to(0., 1., z),
        };
        let close = hands.handle(
            press(0, z),
            SimInstant::START,
            &cockpit,
            &scene,
            &pos,
            &poses,
        );
        assert_eq!(close.len(), 2);
        assert!(
            hands
                .handle(
                    press(1, -z),
                    SimInstant::START,
                    &cockpit,
                    &scene,
                    &pos,
                    &poses
                )
                .is_empty()
        );
        assert!(!hands.is_holding_hand(1));
        apply_all(&cockpit, &mut pos, &close);
        assert_eq!(pos.detent(arm), Some(1));
        assert_eq!(pos.detent(switch), Some(detent));
        let release = if z > 0. {
            hands.cancel(&cockpit)
        } else {
            hands.handle(
                PointerEvent::Release { hand: 0 },
                SimInstant::START,
                &cockpit,
                &scene,
                &pos,
                &poses,
            )
        };
        assert_eq!(release.len(), 2);
        apply_all(&cockpit, &mut pos, &release);
        assert_eq!(pos.detent(arm), Some(0));
        assert_eq!(pos.detent(switch), Some(0));
    }
    Ok(())
}

#[test]
fn a_stuck_contact_cannot_be_completed_by_a_pointer() -> Result {
    let cockpit = panel(false);
    let scene = CockpitScene::from_json(FILE, &cockpit)?;
    let arm = cockpit.find("btn.test").ok_or("arm")?;
    let mut hands = PointerSession::default();
    let mut pos = cockpit.at_rest();
    cockpit.work(&mut pos, arm, ControlWork::ToDetent(1))?;
    let mut poses = PoseBuffer::default();
    scene.evaluate(&pos, &Default::default(), &mut poses);
    let press = PointerEvent::Press {
        hand: 0,
        ray: ray_to(0., 1., -0.1),
    };
    assert!(
        hands
            .handle(press, SimInstant::START, &cockpit, &scene, &pos, &poses)
            .is_empty()
    );
    assert!(hands.cancel(&cockpit).is_empty());
    Ok(())
}

#[test]
fn avionics_take_precedence_and_bad_contacts_are_rejected() -> Result {
    let deck = panel(true);
    let scene = CockpitScene::from_json(FILE, &deck)?;
    assert!(scene.contains_control(deck.find("deck").ok_or("deck")?));
    assert!(!scene.contains_control(deck.find("trim").ok_or("trim")?));
    for (a, b) in [
        ("nose up", "neutral"),
        ("nose up", "unknown"),
        ("btn.test", "cb.one"),
        ("btn.test", "sw.guarded"),
        ("btn.test", "trim"),
        ("btn.test", "missing"),
        ("[\"deck\"]", "[\"typo\"]"),
        ("{\"id\":\"deck\"", "{\"id\":\"btn.test\"},{\"id\":\"deck\""),
    ] {
        assert!(
            CockpitScene::from_json(&FILE.replace(a, b), &panel(false)).is_err(),
            "{b}"
        );
    }
    Ok(())
}
