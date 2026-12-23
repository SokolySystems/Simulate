//! The front of the display with its knobs and keys, and the autopilot's mode controller
//! above it, for a crew that works them with a mouse or on a touch screen.
//!
//! The host draws the [`Face`] and lays the display's picture on its [`SCREEN`]. A pointer
//! on the face comes out as what the crew worked: the glass, a knob, a key, a button of
//! the controller.

mod draw;
pub(crate) mod layout;
#[cfg(test)]
mod tests;

use std::time::Duration;

use sim_glass::{
    CanvasBuffers, Faces, GlassError, Knob, KnobRing, Point, SceneSlot, TouchPhase, UnitInput, pt,
};

use crate::unit::{Key, SCREEN_PX};
use sim3x_avionics::command::Select;
use sim3x_avionics::suite::afcs::{Afcs, AfcsKey};

use draw::Look;
pub use layout::{FACE_PX, SCREEN};
use layout::{Grip, Selector, knob_centre, selector_centre};

/// Pressing a key this long is holding it.
const HOLD: Duration = Duration::from_millis(700);
/// Detents in one turn of a knob.
const DETENTS: f32 = 24.0;
/// A finger that moved a knob less than this pressed it, detents.
const STILL: f32 = 0.4;
/// Travel of the wheel for one click, pixels.
const CLICK_PX: f32 = 14.0;

/// What the crew worked on the face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Worked {
    /// Something of the display.
    Display(UnitInput<Key>),
    /// A button of the autopilot.
    Autopilot(AfcsKey),
    /// A knob of the autopilot's controller.
    Select(Select),
    /// The disconnect button went down or came up.
    Disconnect(bool),
    /// The electric trim switch is held nose up (1) or nose down (-1), or was let go (0).
    Trim(i8),
}

/// A finger on the face.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Finger {
    id: u32,
    grip: Grip,
    at: Point,
    since: Duration,
    /// How far it moved what it holds and has not yet given out, detents or clicks.
    owed: f32,
    /// How far it moved it in all, whichever way.
    moved: f32,
    held: bool,
}

/// The front of the display and the mode controller.
#[derive(Debug)]
pub struct Face {
    buffers: CanvasBuffers,
    fingers: Vec<Finger>,
    /// Detents each ring stands from where it stood at first, by knob and ring.
    turned: [[i32; 2]; 2],
    /// The same for the controller's knobs.
    selected: [i32; 2],
    /// Credits of what the display shows, lettered on the case.
    credit: String,
    drawn: Option<Look>,
}

impl Face {
    /// A face lettered in `faces`.
    #[must_use]
    pub fn new(faces: Faces) -> Self {
        Self {
            buffers: CanvasBuffers::new(faces),
            fingers: Vec::new(),
            turned: [[0; 2]; 2],
            selected: [0; 2],
            credit: String::new(),
            drawn: None,
        }
    }

    /// Letters `credit` on the case, for the maps the display shows.
    pub fn credit(&mut self, credit: &str) {
        credit.clone_into(&mut self.credit);
    }

    /// Whether finger `id` went down on the face and is still there.
    #[must_use]
    pub fn holds(&self, id: u32) -> bool {
        self.fingers.iter().any(|finger| finger.id == id)
    }

    /// Takes a finger, or the mouse with its button down, at `at` on the face.
    pub fn finger(
        &mut self,
        id: u32,
        phase: TouchPhase,
        at: Point,
        now: Duration,
    ) -> Option<Worked> {
        if phase == TouchPhase::Down {
            let grip = layout::grip_at(at)?;
            self.fingers.retain(|finger| finger.id != id);
            self.fingers.push(Finger {
                id,
                grip,
                at,
                since: now,
                owed: 0.0,
                moved: 0.0,
                held: false,
            });
            return match grip {
                Grip::Screen => Some(on_screen(id, phase, at)),
                Grip::Disconnect => Some(Worked::Disconnect(true)),
                Grip::Trim(toward) => Some(Worked::Trim(toward)),
                _ => None,
            };
        }
        let index = self.fingers.iter().position(|finger| finger.id == id)?;
        if phase == TouchPhase::Move {
            let finger = self.fingers.get_mut(index)?;
            let worked = finger.moved_to(at);
            return worked.inspect(|worked| self.turn(worked));
        }
        let finger = self.fingers.remove(index);
        finger.lifted(phase, at)
    }

    /// The key that has now been held long enough to count as held, if one has.
    pub fn held(&mut self, now: Duration) -> Option<Worked> {
        let finger = self.fingers.iter_mut().find(|finger| {
            matches!(finger.grip, Grip::Key(_))
                && !finger.held
                && now.saturating_sub(finger.since) >= HOLD
        })?;
        finger.held = true;
        let Grip::Key(key) = finger.grip else {
            return None;
        };
        Some(Worked::Display(UnitInput::HoldKey(key)))
    }

    /// Turns what lies at `at` by `detents`, as a mouse wheel does; clockwise and nose up
    /// are positive.
    pub fn scroll(&mut self, at: Point, detents: i32) -> Option<Worked> {
        let worked = match layout::grip_at(at)? {
            Grip::Knob(knob, ring) => Some(turn(knob, ring, detents)),
            Grip::Wheel => Some(Worked::Autopilot(AfcsKey::Wheel(detents))),
            Grip::Selector(selector) => Some(Worked::Select(selector.turned(detents))),
            _ => None,
        };
        worked.inspect(|worked| self.turn(worked))
    }

    /// Draws the face with the controller's lights as `afcs` has them, unless it would look
    /// as it did when last drawn.
    ///
    /// # Errors
    ///
    /// When the scene is larger than one can be.
    pub fn draw(&mut self, afcs: &Afcs) -> Result<Option<SceneSlot>, GlassError> {
        let look = Look::of(self, afcs);
        if self.drawn.as_ref() == Some(&look) {
            return Ok(None);
        }
        let scene = self.buffers.scene(|canvas| draw::face(canvas, &look))?;
        self.drawn = Some(look);
        Ok(Some(SceneSlot {
            rect: layout::WHOLE,
            scene,
        }))
    }

    /// Draws the face again even if it looks the same, as on a new picture.
    pub fn forget_drawing(&mut self) {
        self.drawn = None;
    }

    fn turn(&mut self, worked: &Worked) {
        let [heading, altitude] = &mut self.selected;
        match worked {
            Worked::Select(Select::TurnHeading(by)) => *heading = heading.wrapping_add(*by),
            Worked::Select(Select::TurnAltitude(by)) => *altitude = altitude.wrapping_add(*by),
            _ => {}
        }
        if let Worked::Display(UnitInput::Turn {
            knob,
            ring,
            detents,
        }) = worked
            && let Some(turned) = self
                .turned
                .get_mut(*knob as usize)
                .and_then(|rings| rings.get_mut(*ring as usize))
        {
            *turned = turned.wrapping_add(*detents);
        }
    }
}

impl Finger {
    fn moved_to(&mut self, at: Point) -> Option<Worked> {
        let from = std::mem::replace(&mut self.at, at);
        match self.grip {
            Grip::Screen => Some(on_screen(self.id, TouchPhase::Move, at)),
            Grip::Knob(knob, ring) => {
                self.carry(turn_between(knob_centre(knob), from, at) * DETENTS);
                self.whole().map(|detents| turn(knob, ring, detents))
            }
            Grip::Selector(selector) => {
                self.carry(turn_between(selector_centre(selector), from, at) * DETENTS);
                let detents = self.whole()?;
                Some(Worked::Select(selector.turned(detents)))
            }
            Grip::Wheel => {
                self.carry((from.y - at.y) / CLICK_PX);
                let clicks = self.whole()?;
                Some(Worked::Autopilot(AfcsKey::Wheel(clicks)))
            }
            Grip::Key(_) | Grip::Mode(_) | Grip::Disconnect | Grip::Trim(_) | Grip::Case => None,
        }
    }

    fn carry(&mut self, by: f32) {
        self.owed += by;
        self.moved += by.abs();
    }

    /// The whole detents owed, which this gives out.
    fn whole(&mut self) -> Option<i32> {
        let whole = self.owed.trunc();
        self.owed -= whole;
        (whole != 0.0).then_some(whole as i32)
    }

    fn lifted(self, phase: TouchPhase, at: Point) -> Option<Worked> {
        let still_there = phase == TouchPhase::Up && layout::grip_at(at) == Some(self.grip);
        match self.grip {
            Grip::Screen => Some(on_screen(self.id, phase, at)),
            Grip::Disconnect => Some(Worked::Disconnect(false)),
            Grip::Trim(_) => Some(Worked::Trim(0)),
            Grip::Key(key) if still_there && !self.held => {
                Some(Worked::Display(UnitInput::Key(key)))
            }
            Grip::Mode(key) if still_there => Some(Worked::Autopilot(key)),
            Grip::Knob(knob, _) if phase == TouchPhase::Up && self.moved < STILL => {
                Some(Worked::Display(UnitInput::Press(knob)))
            }
            Grip::Selector(selector) if phase == TouchPhase::Up && self.moved < STILL => {
                Some(Worked::Select(selector.pressed()))
            }
            Grip::Wheel if still_there && self.moved < STILL => {
                let up = self.at.y < layout::WHEEL.centre().y;
                Some(Worked::Autopilot(AfcsKey::Wheel(if up { 1 } else { -1 })))
            }
            _ => None,
        }
    }
}

impl Selector {
    const fn turned(self, detents: i32) -> Select {
        match self {
            Self::Heading => Select::TurnHeading(detents),
            Self::Altitude => Select::TurnAltitude(detents),
        }
    }

    const fn pressed(self) -> Select {
        match self {
            Self::Heading => Select::HeadingToCurrent,
            Self::Altitude => Select::AltitudeToCurrent,
        }
    }
}

const fn turn(knob: Knob, ring: KnobRing, detents: i32) -> Worked {
    Worked::Display(UnitInput::Turn {
        knob,
        ring,
        detents,
    })
}

/// A finger at `at` on the face as the display feels it; a finger that slid off the glass
/// is at its edge.
fn on_screen(finger: u32, phase: TouchPhase, at: Point) -> Worked {
    let [width, height] = SCREEN_PX.map(|px| px as f32 - 1.0);
    Worked::Display(UnitInput::Touch {
        finger,
        phase,
        at: pt(
            (at.x - SCREEN.x).clamp(0.0, width),
            (at.y - SCREEN.y).clamp(0.0, height),
        ),
    })
}

/// The part of a turn about `centre` from `from` to `to`, clockwise positive.
fn turn_between(centre: Point, from: Point, to: Point) -> f32 {
    let (a, b) = (
        (from.x - centre.x, from.y - centre.y),
        (to.x - centre.x, to.y - centre.y),
    );
    let (cross, along) = (a.0 * b.1 - a.1 * b.0, a.0 * b.0 + a.1 * b.1);
    if cross == 0.0 && along == 0.0 {
        return 0.0;
    }
    cross.atan2(along) / std::f32::consts::TAU
}
