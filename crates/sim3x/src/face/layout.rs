//! Where everything on the face is.

use sim_glass::{Knob, KnobRing, Point, Rect, pt};

use crate::unit::Key;
use sim3x_avionics::suite::afcs::AfcsKey;

/// Width and height of the face, pixels of the display.
pub const FACE_PX: [u32; 2] = [1_360, 1_068];
/// The display's screen on the face.
pub const SCREEN: Rect = Rect::new(40.0, 148.0, 1_280.0, 768.0);

pub(super) const WHOLE: Rect = Rect::new(0.0, 0.0, 1_360.0, 1_068.0);
pub(super) const CONTROLLER: Rect = Rect::new(0.0, 0.0, 1_360.0, 112.0);
pub(super) const DISPLAY: Rect = Rect::new(0.0, 118.0, 1_360.0, 950.0);
/// The slot for the data card.
pub(super) const CARD: Rect = Rect::new(600.0, 984.0, 160.0, 16.0);
/// The nose up and down wheel.
pub(super) const WHEEL: Rect = Rect::new(808.0, 14.0, 52.0, 84.0);
pub(super) const DISCONNECT: Rect = Rect::new(1_252.0, 24.0, 92.0, 64.0);

pub(super) const OUTER_RADIUS: f32 = 62.0;
pub(super) const INNER_RADIUS: f32 = 37.0;
/// How far beside a ring a finger still takes hold of it.
const AROUND: f32 = 10.0;
const KNOBS_Y: f32 = 992.0;

const KEY: [f32; 2] = [112.0, 58.0];
const MODE_KEY: [f32; 2] = [84.0, 60.0];
const MODE_KEYS_Y: f32 = 34.0;

/// The keys below the screen, with their lettering and their middles.
pub(super) const KEYS: [(Key, &str, f32); 4] = [
    (Key::Nearest, "NRST", 290.0),
    (Key::DirectTo, "", 430.0),
    (Key::Menu, "MENU", 930.0),
    (Key::Back, "BACK", 1_070.0),
];

/// The buttons of the mode controller, with their lettering and their left edges.
pub(super) const MODE_KEYS: [(AfcsKey, &str, f32); 12] = [
    (AfcsKey::TakeoffGoAround, "GA", 20.0),
    (AfcsKey::Heading, "HDG", 124.0),
    (AfcsKey::Track, "TRK", 214.0),
    (AfcsKey::Nav, "NAV", 304.0),
    (AfcsKey::Approach, "APR", 394.0),
    (AfcsKey::Autopilot, "AP", 498.0),
    (AfcsKey::Director, "FD", 588.0),
    (AfcsKey::Level, "LVL", 678.0),
    (AfcsKey::Altitude, "ALT", 880.0),
    (AfcsKey::VerticalSpeed, "VS", 970.0),
    (AfcsKey::Airspeed, "IAS", 1_060.0),
    (AfcsKey::VerticalNav, "VNV", 1_150.0),
];

/// What a finger has hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grip {
    Screen,
    Knob(Knob, KnobRing),
    Key(Key),
    Mode(AfcsKey),
    Wheel,
    Disconnect,
    /// Nothing that moves.
    Case,
}

pub(super) const fn knob_centre(knob: Knob) -> Point {
    match knob {
        Knob::Left => pt(112.0, KNOBS_Y),
        Knob::Right => pt(1_248.0, KNOBS_Y),
    }
}

pub(super) fn key_rect(middle: f32) -> Rect {
    let [width, height] = KEY;
    Rect::centred(pt(middle, KNOBS_Y), width, height)
}

pub(super) const fn mode_key_rect(left: f32) -> Rect {
    let [width, height] = MODE_KEY;
    Rect::new(left, MODE_KEYS_Y, width, height)
}

/// What a finger at `at` takes hold of; `None` beside the face.
pub(super) fn grip_at(at: Point) -> Option<Grip> {
    if SCREEN.contains(at) {
        return Some(Grip::Screen);
    }
    for knob in [Knob::Left, Knob::Right] {
        let centre = knob_centre(knob);
        let away = (at.x - centre.x).hypot(at.y - centre.y);
        if away <= INNER_RADIUS {
            return Some(Grip::Knob(knob, KnobRing::Inner));
        }
        if away <= OUTER_RADIUS + AROUND {
            return Some(Grip::Knob(knob, KnobRing::Outer));
        }
    }
    if let Some((key, _, _)) = KEYS.iter().find(|(_, _, x)| key_rect(*x).contains(at)) {
        return Some(Grip::Key(*key));
    }
    let mode = |(_, _, left): &&(AfcsKey, &str, f32)| mode_key_rect(*left).contains(at);
    if let Some((key, _, _)) = MODE_KEYS.iter().find(mode) {
        return Some(Grip::Mode(*key));
    }
    if WHEEL.contains(at) {
        return Some(Grip::Wheel);
    }
    if DISCONNECT.contains(at) {
        return Some(Grip::Disconnect);
    }
    WHOLE.contains(at).then_some(Grip::Case)
}
