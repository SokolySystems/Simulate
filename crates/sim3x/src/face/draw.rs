//! The look of the face.

use std::f32::consts::TAU;

use sim_glass::{Canvas, FaceId, Knob, LayerId, Point, Rect, Rgba8, Text, polar, pt};

use crate::unit::Key;
use sim3x_avionics::suite::afcs::{Afcs, AfcsKey, Lateral, Vertical};

use super::layout::{
    CARD, CONTROLLER, DISCONNECT, DISPLAY, Grip, INNER_RADIUS, KEYS, MODE_KEYS, OUTER_RADIUS,
    SCREEN, SELECTOR_RADIUS, SELECTORS, TRIM, WHEEL, key_rect, knob_centre, mode_key_rect,
};
use super::{DETENTS, Face};

const CASE: Rgba8 = Rgba8::rgb(37, 39, 42);
const CASE_DARK: Rgba8 = Rgba8::rgb(26, 27, 30);
const CASE_EDGE: Rgba8 = Rgba8::rgb(66, 69, 73);
const GROOVE: Rgba8 = Rgba8::rgb(8, 9, 10);
const CAP: Rgba8 = Rgba8::rgb(52, 55, 59);
const CAP_PRESSED: Rgba8 = Rgba8::rgb(30, 32, 35);
const CAP_EDGE: Rgba8 = Rgba8::rgb(92, 96, 101);
const LETTERS: Rgba8 = Rgba8::rgb(226, 229, 232);
const DIM: Rgba8 = Rgba8::rgb(74, 78, 82);
const CREDIT: Rgba8 = Rgba8::rgb(150, 154, 158);
const RIDGE: Rgba8 = Rgba8::rgb(88, 92, 97);
const LIGHT: Rgba8 = Rgba8::rgb(246, 250, 246);
const RED: Rgba8 = Rgba8::rgb(176, 28, 24);
const RED_PRESSED: Rgba8 = Rgba8::rgb(110, 16, 14);
const RED_EDGE: Rgba8 = Rgba8::rgb(222, 92, 82);

/// Everything the picture of the face depends on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Look {
    lit: [bool; MODE_KEYS.len()],
    pressed: Vec<Grip>,
    turned: [[i32; 2]; 2],
    selected: [i32; 2],
    credit: String,
}

impl Look {
    pub(super) fn of(face: &Face, afcs: &Afcs) -> Self {
        Self {
            lit: MODE_KEYS.map(|(key, _, _)| lit(key, afcs)),
            pressed: face
                .fingers
                .iter()
                .map(|finger| finger.grip)
                .filter(|grip| !matches!(grip, Grip::Screen | Grip::Case))
                .collect(),
            turned: face.turned,
            selected: face.selected,
            credit: face.credit.clone(),
        }
    }

    /// Whether the light over the controller's button `index` is on.
    #[cfg(test)]
    pub(super) fn lit(&self, index: usize) -> bool {
        self.lit[index]
    }

    fn pressed(&self, grip: Grip) -> bool {
        self.pressed.contains(&grip)
    }
}

/// Whether the light over a button of the controller is on: its mode flies or is armed.
fn lit(key: AfcsKey, afcs: &Afcs) -> bool {
    let lateral = |modes: &[Lateral]| {
        afcs.director
            && (modes.contains(&afcs.lateral)
                || afcs
                    .lateral_armed
                    .is_some_and(|armed| modes.contains(&armed)))
    };
    let vertical = |modes: &[Vertical]| {
        afcs.director
            && (modes.contains(&afcs.vertical)
                || [afcs.path_armed, afcs.altitude_armed]
                    .iter()
                    .flatten()
                    .any(|armed| modes.contains(armed)))
    };
    let on_glidepath = || vertical(&[Vertical::Glidepath, Vertical::Glideslope]);
    match key {
        AfcsKey::Autopilot => afcs.engaged,
        AfcsKey::Director => afcs.director,
        AfcsKey::Level => afcs.director && afcs.lateral == Lateral::Level,
        AfcsKey::Heading => afcs.director && afcs.lateral == Lateral::Heading,
        AfcsKey::Track => afcs.director && afcs.lateral == Lateral::Track,
        AfcsKey::Nav => {
            let courses = [
                Lateral::Gps,
                Lateral::Vor,
                Lateral::Localizer,
                Lateral::BackCourse,
            ];
            !on_glidepath() && lateral(&courses)
        }
        AfcsKey::Approach => on_glidepath(),
        AfcsKey::Altitude => afcs.director && afcs.vertical == Vertical::Altitude,
        AfcsKey::VerticalSpeed => afcs.director && afcs.vertical == Vertical::VerticalSpeed,
        AfcsKey::Airspeed => afcs.director && afcs.vertical == Vertical::Airspeed,
        AfcsKey::VerticalNav => vertical(&[Vertical::Profile]),
        AfcsKey::TakeoffGoAround => {
            afcs.director && matches!(afcs.lateral, Lateral::Takeoff | Lateral::GoAround)
        }
        _ => false,
    }
}

pub(super) fn face(canvas: &mut Canvas<'_>, look: &Look) {
    canvas.layer(LayerId::Annunciation);
    controller(canvas, look);
    case(canvas, DISPLAY);
    canvas.rounded(
        SCREEN.inset(-7.0),
        8.0,
        Some(GROOVE),
        Some((1.5, CASE_EDGE)),
    );
    canvas.fill(SCREEN, Rgba8::rgb(0, 0, 0));
    for (key, name, middle) in KEYS {
        let place = key_rect(middle);
        let pressed = look.pressed(Grip::Key(key));
        cap(canvas, place, pressed);
        if key == Key::DirectTo {
            direct_to(canvas, place.centre());
        } else {
            canvas.text(place.centre(), lettering(25.0), name);
        }
    }
    canvas.rounded(
        CARD.inset(-5.0),
        6.0,
        Some(CASE_DARK),
        Some((1.0, CASE_EDGE)),
    );
    canvas.rounded(CARD, 4.0, Some(GROOVE), None);
    canvas.text(pt(680.0, 1_026.0), lettering(20.0).coloured(DIM), "SIM3X");
    let credit = Text::new(FaceId::Condensed, 12.0, CREDIT);
    canvas.text(pt(680.0, 1_048.0), credit, &look.credit);
    knob(canvas, look, Knob::Left);
    knob(canvas, look, Knob::Right);
}

const fn lettering(size: f32) -> Text {
    Text::new(FaceId::Bold, size, LETTERS)
}

/// A case with a rounded edge that catches the light from above.
fn case(canvas: &mut Canvas<'_>, r: Rect) {
    canvas.rounded(r, 22.0, Some(CASE), Some((2.0, CASE_EDGE)));
    canvas.rounded(r.inset(9.0), 16.0, None, Some((1.5, CASE_DARK)));
}

fn cap(canvas: &mut Canvas<'_>, r: Rect, pressed: bool) {
    canvas.rounded(r.inset(-4.0), 13.0, Some(GROOVE), None);
    let fill = if pressed { CAP_PRESSED } else { CAP };
    canvas.rounded(r, 10.0, Some(fill), Some((1.5, CAP_EDGE)));
}

fn controller(canvas: &mut Canvas<'_>, look: &Look) {
    case(canvas, CONTROLLER);
    for ((key, name, left), lit) in MODE_KEYS.iter().zip(look.lit) {
        let place = mode_key_rect(*left);
        cap(canvas, place, look.pressed(Grip::Mode(*key)));
        canvas.text(place.centre(), lettering(24.0), name);
        let (x, y) = (place.centre().x, place.y - 9.0);
        let light = if lit { LIGHT } else { CASE_DARK };
        canvas.polygon(
            &[pt(x - 8.0, y - 8.0), pt(x + 8.0, y - 8.0), pt(x, y)],
            light,
        );
    }
    for ((_, name, centre), detents) in SELECTORS.iter().zip(look.selected) {
        canvas.text(pt(centre.x, 15.0), lettering(12.0), name);
        canvas.disc(*centre, SELECTOR_RADIUS + 4.0, GROOVE);
        canvas.disc(*centre, SELECTOR_RADIUS, CAP);
        canvas.ring(*centre, SELECTOR_RADIUS, 1.5, CAP_EDGE);
        let grip = [SELECTOR_RADIUS - 9.0, SELECTOR_RADIUS - 2.0];
        ridges(canvas, *centre, grip, 18, detents as f32 / DETENTS * TAU);
        canvas.disc(*centre, SELECTOR_RADIUS - 12.0, CASE);
    }
    wheel(canvas, look.pressed(Grip::Wheel));
    let pressed = look.pressed(Grip::Disconnect);
    canvas.rounded(DISCONNECT.inset(-4.0), 15.0, Some(GROOVE), None);
    let fill = if pressed { RED_PRESSED } else { RED };
    canvas.rounded(DISCONNECT, 12.0, Some(fill), Some((1.5, RED_EDGE)));
    let middle = DISCONNECT.centre();
    canvas.text(middle, lettering(16.0), "AP DISC");
    canvas.text(pt(middle.x, 65.0), lettering(11.0), "TRIM");
    for (toward, name, half) in TRIM {
        cap(canvas, half, look.pressed(Grip::Trim(toward)));
        canvas.text(half.centre(), lettering(14.0), name);
    }
}

fn wheel(canvas: &mut Canvas<'_>, pressed: bool) {
    canvas.rounded(WHEEL.inset(-4.0), 8.0, Some(GROOVE), None);
    canvas.rounded(WHEEL, 6.0, Some(CASE_DARK), Some((1.0, CAP_EDGE)));
    let ridge = if pressed { CAP_EDGE } else { RIDGE };
    for step in 1..8_u8 {
        // The ridges close up toward the edges, where the wheel curves away.
        let turned = (f32::from(step) / 8.0) * std::f32::consts::PI;
        let y = WHEEL.centre().y - turned.cos() * (WHEEL.h / 2.0 - 4.0);
        canvas.line(pt(WHEEL.x + 6.0, y), pt(WHEEL.right() - 6.0, y), 2.0, ridge);
    }
    let left = WHEEL.x - 2.0;
    canvas.text(pt(left - 16.0, WHEEL.y + 10.0), lettering(16.0), "UP");
    canvas.text(pt(left - 16.0, WHEEL.bottom() - 8.0), lettering(16.0), "DN");
}

fn knob(canvas: &mut Canvas<'_>, look: &Look, knob: Knob) {
    let centre = knob_centre(knob);
    let rings = look.turned.get(knob as usize).copied().unwrap_or_default();
    let [outer, inner] = rings.map(|detents| detents as f32 / DETENTS * TAU);
    canvas.disc(centre, OUTER_RADIUS + 5.0, GROOVE);
    canvas.disc(centre, OUTER_RADIUS, CAP);
    canvas.ring(centre, OUTER_RADIUS, 1.5, CAP_EDGE);
    ridges(
        canvas,
        centre,
        [INNER_RADIUS + 11.0, OUTER_RADIUS - 3.0],
        24,
        outer,
    );
    canvas.disc(centre, INNER_RADIUS + 3.0, GROOVE);
    canvas.disc(centre, INNER_RADIUS, CAP);
    canvas.ring(centre, INNER_RADIUS, 1.5, CAP_EDGE);
    ridges(
        canvas,
        centre,
        [INNER_RADIUS - 11.0, INNER_RADIUS - 3.0],
        16,
        inner,
    );
    canvas.disc(centre, INNER_RADIUS - 14.0, CASE);
}

/// The grip of a ring, turned with it.
fn ridges(canvas: &mut Canvas<'_>, centre: Point, [from, to]: [f32; 2], count: u8, turned: f32) {
    for ridge in 0..count {
        let angle = turned + f32::from(ridge) / f32::from(count) * TAU;
        let (inside, outside) = (polar(centre, from, angle), polar(centre, to, angle));
        canvas.line(inside, outside, 3.0, RIDGE);
    }
}

/// The arrow through a D that stands for direct-to.
fn direct_to(canvas: &mut Canvas<'_>, at: Point) {
    canvas.text(at, lettering(32.0), "D");
    canvas.line(pt(at.x - 28.0, at.y), pt(at.x + 20.0, at.y), 3.0, LETTERS);
    let tip = at.x + 32.0;
    canvas.polygon(
        &[
            pt(tip, at.y),
            pt(tip - 13.0, at.y - 7.0),
            pt(tip - 13.0, at.y + 7.0),
        ],
        LETTERS,
    );
}
