//! A crew that sees what is drawn and touches it.

use std::time::Duration;

use indicate_instrument_scene::{Cmd, SceneCmds};
use sim_glass::{Faces, Knob, KnobRing, Point, TouchPhase, UnitFrame, UnitInput, pt};

use crate::unit::act::{Act, KeyCap, Popup};
use crate::unit::data_bar::HEIGHT;
use crate::unit::{DisplayUnit, Key};
use sim3x_avionics::demo::Flier;

/// The crew, its display and the aircraft it flies in.
pub(super) struct Crew {
    pub(super) unit: DisplayUnit,
    pub(super) flier: Flier,
    pub(super) now: Duration,
    frame: UnitFrame,
}

impl Crew {
    /// As power comes on.
    pub(super) fn at_startup() -> Self {
        let mut crew = Self {
            unit: DisplayUnit::new(Faces::load().unwrap()),
            flier: Flier::touring(),
            now: Duration::from_secs(5),
            frame: UnitFrame::default(),
        };
        crew.look();
        crew
    }

    /// With the instruments up, beside the map.
    pub(super) fn aboard() -> Self {
        let mut crew = Self::at_startup();
        crew.unit.pass_startup();
        crew.look();
        crew
    }

    /// Draws the display.
    pub(super) fn look(&mut self) {
        let Self { unit, flier, .. } = self;
        self.frame = unit.draw(&flier.suite, &flier.world, self.now).unwrap();
    }

    /// Flies on for `seconds` and looks again.
    pub(super) fn pass(&mut self, seconds: f64) {
        self.flier.fly(seconds);
        self.now += Duration::from_secs_f64(seconds);
        self.look();
    }

    pub(super) fn frame(&self) -> &UnitFrame {
        &self.frame
    }

    pub(super) fn scene_bytes(&self) -> usize {
        let scenes = self.frame.sheets.iter().flat_map(|sheet| &sheet.scenes);
        scenes.map(|slot| slot.scene.len()).sum()
    }

    /// How often `text` is lettered on the whole display.
    pub(super) fn lettered(&self, text: &str) -> usize {
        let scenes = self.frame().sheets.iter().flat_map(|sheet| &sheet.scenes);
        let places = scenes.flat_map(|slot| slot.scene.windows(text.len()));
        places.filter(|place| *place == text.as_bytes()).count()
    }

    /// How often `text` alone is lettered on the bar along the top.
    pub(super) fn marked(&self, text: &str) -> usize {
        let scenes = self.frame().sheets.iter().flat_map(|sheet| &sheet.scenes);
        let drawn = scenes.flat_map(|slot| SceneCmds::new(&slot.scene).unwrap());
        drawn
            .filter(|command| {
                matches!(command, Ok(Cmd::Text { y, text: lettered, .. })
                    if *y < HEIGHT && *lettered == text)
            })
            .count()
    }

    pub(super) fn top(&self) -> Option<&Popup> {
        self.unit.state.popups.last()
    }

    pub(super) fn input(&mut self, input: UnitInput<Key>) {
        let Self { unit, flier, .. } = self;
        let commands = unit.handle(&input, &flier.suite, &flier.world, self.now);
        for command in commands {
            self.flier.send(command);
        }
        self.now += Duration::from_millis(40);
    }

    /// Gives the avionics time to do what was asked and looks again.
    fn settle(&mut self) {
        self.pass(0.1);
    }

    /// Moves a finger through `places`, lifting it at the last.
    pub(super) fn finger(&mut self, places: &[Point]) {
        for (index, at) in places.iter().enumerate() {
            let phase = if index == 0 {
                TouchPhase::Down
            } else {
                TouchPhase::Move
            };
            self.touch(0, phase, *at);
        }
        if let Some(at) = places.last() {
            self.touch(0, TouchPhase::Up, *at);
        }
        self.settle();
    }

    pub(super) fn touch(&mut self, finger: u32, phase: TouchPhase, at: Point) {
        self.input(UnitInput::Touch { finger, phase, at });
    }

    /// The place that reaches the topmost region `wanted` accepts, if one can be reached.
    pub(super) fn place(&self, wanted: impl Fn(&Act) -> bool) -> Option<Point> {
        let hits = &self.unit.hits;
        let screen = crate::unit::painter::SCREEN;
        hits.iter().enumerate().rev().find_map(|(index, hit)| {
            if !wanted(&hit.action) {
                return None;
            }
            let above = |at: Point| {
                let mut later = hits.iter().skip(index + 1);
                later.any(|other| other.rect.contains(at))
            };
            // The middle first, then a grid of other places a finger may try.
            let places = [5_u8, 2, 8, 1, 9, 3, 7];
            let share = |tenths: u8| f32::from(tenths) / 10.0;
            places
                .iter()
                .flat_map(|y| places.iter().map(move |x| (*x, *y)))
                .map(|(x, y)| {
                    pt(
                        hit.rect.x + hit.rect.w * share(x),
                        hit.rect.y + hit.rect.h * share(y),
                    )
                })
                .find(|at| screen.contains(*at) && !above(*at))
        })
    }

    pub(super) fn offers(&self, wanted: impl Fn(&Act) -> bool) -> bool {
        self.place(wanted).is_some()
    }

    /// Touches what `wanted` accepts.
    pub(super) fn tap_on(&mut self, wanted: impl Fn(&Act) -> bool) {
        let at = self.place(wanted);
        assert!(at.is_some(), "nothing like that to touch");
        self.finger(&[at.unwrap()]);
    }

    /// Touches what does `act`.
    pub(super) fn tap(&mut self, act: &Act) {
        assert!(self.offers(|other| other == act), "no {act:?} to touch");
        self.tap_on(|other| other == act);
    }

    /// Opens a window.
    pub(super) fn open(&mut self, popup: Popup) {
        self.unit.state.open(popup);
        self.look();
    }

    /// Types on the open keypad and enters.
    pub(super) fn enter(&mut self, typed: &str) {
        for letter in typed.chars() {
            self.tap(&Act::Key(KeyCap::Type(letter)));
        }
        self.tap(&Act::Key(KeyCap::Enter));
    }

    pub(super) fn key(&mut self, key: Key) {
        self.input(UnitInput::Key(key));
        self.settle();
    }

    pub(super) fn hold(&mut self, key: Key) {
        self.input(UnitInput::HoldKey(key));
        self.settle();
    }

    pub(super) fn turn(&mut self, knob: Knob, inner: bool, detents: i32) {
        let ring = if inner {
            KnobRing::Inner
        } else {
            KnobRing::Outer
        };
        self.input(UnitInput::Turn {
            knob,
            ring,
            detents,
        });
        self.settle();
    }

    pub(super) fn page_knob(&mut self, pages: i32) {
        self.turn(Knob::Right, false, pages);
    }

    pub(super) fn press(&mut self, knob: Knob) {
        self.input(UnitInput::Press(knob));
        self.settle();
    }
}
