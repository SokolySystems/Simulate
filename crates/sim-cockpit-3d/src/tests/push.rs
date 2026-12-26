//! A knob that is turned and pushed in one spot, and controls that only some avionics bring.

use sim_aircraft_systems::{Cockpit, ControlKind, Panel, Positions, Travel};
use sim_core::{ControlWork, CrewAction, SimInstant, TICKS_PER_SECOND, TickSpan};

use super::{apply_all, ctrl, detents_2, ray_to};
use crate::{Cockpit3dError, CockpitScene, PointerEvent, PointerSession, PoseBuffer};

const IN: ControlWork = ControlWork::ToDetent(1);

fn cockpit() -> Cockpit {
    let key = |id| {
        ctrl(
            id,
            ControlKind::Button,
            detents_2("out", "in", true, 0),
            None,
        )
    };
    let latch = detents_2("off", "on", false, 0);
    Cockpit {
        panels: vec![Panel {
            id: "left".to_owned(),
            title: "Left".to_owned(),
            controls: vec![
                ctrl("left.heading", ControlKind::Knob, Travel::Endless, None),
                key("left.heading_push"),
                key("left.menu"),
                ctrl("left.latch", ControlKind::Button, latch, None),
            ],
            indicators: Vec::new(),
        }],
    }
}

/// An entry of `id` at `x` with `more` fields.
fn entry(id: &str, x: f64, more: &str) -> String {
    format!(
        r#"{{"id":"{id}",{more}"touch":[{{"centre":[{x},1,0],
           "axes":[[1,0,0],[0,1,0],[0,0,1]],"half":[0.01,0.01,0.01]}}]}}"#
    )
}

fn scene(entries: &[String]) -> Result<CockpitScene, Cockpit3dError> {
    let entries = entries.join(",");
    let json = format!(r#"{{"schema_version":1,"controls":[{entries}]}}"#);
    CockpitScene::from_json(&json, &cockpit())
}

struct Rig {
    cockpit: Cockpit,
    scene: CockpitScene,
    pos: Positions,
    poses: PoseBuffer,
    session: PointerSession,
    now: SimInstant,
}

impl Rig {
    fn new() -> Self {
        let cockpit = cockpit();
        let push = r#""push":"left.heading_push","#;
        let scene = scene(&[entry("left.heading", 0.0, push)]).unwrap();
        let pos = cockpit.at_rest();
        let mut poses = PoseBuffer::default();
        scene.evaluate(&pos, &mut poses);
        Self {
            cockpit,
            scene,
            pos,
            poses,
            session: PointerSession::default(),
            now: SimInstant::START,
        }
    }

    /// The names of the controls that `actions` work and how, carried out.
    fn done(&mut self, actions: &[CrewAction]) -> Vec<(&'static str, ControlWork)> {
        apply_all(&self.cockpit, &mut self.pos, actions);
        let names = ["turn", "push"];
        actions
            .iter()
            .map(|action| match *action {
                CrewAction::WorkControl {
                    control_id, work, ..
                } => (names[usize::from(control_id)], work),
                other => panic!("unexpected action {other:?}"),
            })
            .collect()
    }

    fn send(&mut self, event: PointerEvent) -> Vec<(&'static str, ControlWork)> {
        let (cockpit, scene) = (&self.cockpit, &self.scene);
        let session = &mut self.session;
        let actions = session.handle(event, self.now, cockpit, scene, &self.pos, &self.poses);
        self.done(&actions)
    }

    fn press(&mut self) -> Vec<(&'static str, ControlWork)> {
        let ray = ray_to(0.0, 1.0, 0.0);
        self.send(PointerEvent::Press { hand: 0, ray })
    }

    fn drag(&mut self, right_px: f64) -> Vec<(&'static str, ControlWork)> {
        let delta_px = [right_px, 0.0];
        self.send(PointerEvent::Drag { hand: 0, delta_px })
    }

    fn release(&mut self) -> Vec<(&'static str, ControlWork)> {
        self.send(PointerEvent::Release { hand: 0 })
    }

    /// Lets a tenth of a second pass.
    fn tenth(&mut self) -> Vec<(&'static str, ControlWork)> {
        self.now = self
            .now
            .advanced(TickSpan::from_ticks(TICKS_PER_SECOND / 10));
        let actions = self.session.stay(self.now, &self.cockpit, &self.pos);
        self.done(&actions)
    }
}

#[test]
fn a_click_pushes_it_once_and_turns_nothing() {
    let mut rig = Rig::new();
    assert_eq!(rig.press(), [], "it may yet be a turn");
    assert_eq!(
        rig.release(),
        [("push", IN), ("push", ControlWork::Release)]
    );
    assert_eq!(rig.pos, rig.cockpit.at_rest());
}

#[test]
fn a_drag_turns_it_and_does_not_push_it() {
    let mut rig = Rig::new();
    rig.press();
    assert_eq!(rig.drag(24.0), [("turn", ControlWork::Turn(2))]);
    for _ in 0..10 {
        assert_eq!(rig.tenth(), []);
    }
    assert_eq!(rig.release(), []);
}

/// It stays in for as long as the hand is there, and turns meanwhile.
#[test]
fn a_hand_that_stays_still_holds_it_in() {
    let mut rig = Rig::new();
    rig.press();
    let asked: Vec<_> = (0..20).flat_map(|_| rig.tenth()).collect();
    assert_eq!(asked, [("push", IN)], "once, without repeats");
    assert_eq!(rig.drag(12.0), [("turn", ControlWork::Turn(1))]);
    assert_eq!(rig.release(), [("push", ControlWork::Release)]);
}

#[test]
fn a_cancelled_hand_lets_it_out_and_does_not_click() {
    let mut rig = Rig::new();
    rig.press();
    assert_eq!(rig.send(PointerEvent::Cancel { hand: 0 }), []);
    rig.press();
    for _ in 0..5 {
        rig.tenth();
    }
    let actions = rig.session.cancel(&rig.cockpit);
    assert_eq!(rig.done(&actions), [("push", ControlWork::Release)]);
}

#[test]
fn only_a_knob_without_ends_pushes_and_only_a_button_that_springs_back() {
    let refused = |id, push: &str| {
        let push = format!(r#""push":"{push}","#);
        let made = scene(&[entry(id, 0.0, &push)]);
        matches!(made, Err(Cockpit3dError::InvalidPush { .. }))
    };
    assert!(refused("left.menu", "left.heading_push"));
    assert!(refused("left.heading", "left.latch"));
    assert!(refused("left.heading", "left.nothing"));
    assert!(!refused("left.heading", "left.heading_push"));
}

/// An entry that the manifest marks as the avionics' may name nothing. Any other may not.
#[test]
fn only_a_marked_control_may_be_missing() {
    const MARK: &str = r#""avionics":true,"#;
    let known = entry("left.menu", 0.5, r#""carried_by":["right.menu"],"#);
    let marked = [known.clone(), entry("right.menu", 0.0, MARK)];
    let made = scene(&marked).unwrap();
    assert_eq!(made.left_out(), ["right.menu"]);
    assert_eq!(made.control_count(), 1);
    let menu = cockpit().find("left.menu").unwrap();
    assert!(made.reaches(menu));

    let unmarked = [known, entry("right.menu", 0.0, "")];
    let refused = scene(&unmarked).unwrap_err();
    assert!(matches!(refused, Cockpit3dError::UnknownControl(id) if id == "right.menu"));
    // The mark excuses a control that is missing, and nothing else.
    let wrong = r#""avionics":true,"guard":{"kind":"cover"},"#;
    let refused = scene(&[entry("left.menu", 0.0, wrong)]).unwrap_err();
    assert!(matches!(refused, Cockpit3dError::InvalidGuard { .. }));
}

#[test]
fn a_push_is_reached_through_its_knob() {
    let rig = Rig::new();
    let id = |name| rig.cockpit.find(name).unwrap();
    assert!(rig.scene.reaches(id("left.heading")));
    assert!(rig.scene.reaches(id("left.heading_push")));
    assert!(!rig.scene.reaches(id("left.menu")));
}
