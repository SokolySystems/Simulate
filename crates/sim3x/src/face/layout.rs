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
pub(super) const WHEEL: Rect = Rect::new(714.0, 14.0, 46.0, 84.0);
pub(super) const DISCONNECT: Rect = Rect::new(1_266.0, 12.0, 82.0, 42.0);
/// The halves of the electric trim switch, with where each runs the trim.
pub(super) const TRIM: [(i8, &str, Rect); 2] = [
    (-1, "DN", Rect::new(1_266.0, 74.0, 40.0, 28.0)),
    (1, "UP", Rect::new(1_308.0, 74.0, 40.0, 28.0)),
];
/// The knobs of the mode controller, with their lettering.
pub(super) const SELECTORS: [(Selector, &str, Point); 2] = [
    (Selector::Heading, "HDG/TRK", pt(54.0, 60.0)),
    (Selector::Altitude, "ALT SEL", pt(1_132.0, 60.0)),
];
pub(super) const SELECTOR_RADIUS: f32 = 32.0;

pub(super) const OUTER_RADIUS: f32 = 62.0;
pub(super) const INNER_RADIUS: f32 = 37.0;
/// How far beside a ring a finger still takes hold of it.
const AROUND: f32 = 10.0;
const KNOBS_Y: f32 = 992.0;

const KEY: [f32; 2] = [112.0, 58.0];
const MODE_KEY: [f32; 2] = [72.0, 60.0];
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
    (AfcsKey::TakeoffGoAround, "GA", 1_182.0),
    (AfcsKey::Heading, "HDG", 100.0),
    (AfcsKey::Track, "TRK", 178.0),
    (AfcsKey::Nav, "NAV", 256.0),
    (AfcsKey::Approach, "APR", 334.0),
    (AfcsKey::Autopilot, "AP", 424.0),
    (AfcsKey::Director, "FD", 502.0),
    (AfcsKey::Level, "LVL", 580.0),
    (AfcsKey::Altitude, "ALT", 776.0),
    (AfcsKey::VerticalSpeed, "VS", 854.0),
    (AfcsKey::Airspeed, "IAS", 932.0),
    (AfcsKey::VerticalNav, "VNV", 1_010.0),
];

/// A knob of the mode controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Selector {
    Heading,
    Altitude,
}

/// What a finger has hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grip {
    Screen,
    Knob(Knob, KnobRing),
    Key(Key),
    Mode(AfcsKey),
    Wheel,
    Disconnect,
    Trim(i8),
    Selector(Selector),
    /// Nothing that moves.
    Case,
}

pub(crate) const fn knob_centre(knob: Knob) -> Point {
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

fn within(at: Point, centre: Point, radius: f32) -> bool {
    (at.x - centre.x).hypot(at.y - centre.y) <= radius
}

pub(super) const fn selector_centre(selector: Selector) -> Point {
    let [(_, _, heading), (_, _, altitude)] = SELECTORS;
    match selector {
        Selector::Heading => heading,
        Selector::Altitude => altitude,
    }
}

/// What a finger at `at` takes hold of; `None` beside the face.
pub(super) fn grip_at(at: Point) -> Option<Grip> {
    if SCREEN.contains(at) {
        return Some(Grip::Screen);
    }
    for knob in [Knob::Left, Knob::Right] {
        let centre = knob_centre(knob);
        if within(at, centre, INNER_RADIUS) {
            return Some(Grip::Knob(knob, KnobRing::Inner));
        }
        if within(at, centre, OUTER_RADIUS + AROUND) {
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
    if let Some((selector, _, _)) = SELECTORS
        .iter()
        .find(|(_, _, centre)| within(at, *centre, SELECTOR_RADIUS + 4.0))
    {
        return Some(Grip::Selector(*selector));
    }
    if WHEEL.contains(at) {
        return Some(Grip::Wheel);
    }
    if DISCONNECT.contains(at) {
        return Some(Grip::Disconnect);
    }
    if let Some((toward, _, _)) = TRIM.iter().find(|(_, _, half)| half.contains(at)) {
        return Some(Grip::Trim(*toward));
    }
    WHOLE.contains(at).then_some(Grip::Case)
}
