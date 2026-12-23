//! The autopilot's status box along the top of the flight instruments: what the autopilot
//! does, the lateral mode with the armed one at its left, the vertical mode with the armed
//! ones at its right.

use sim_glass::{Align, GroupId, LayerId, Point, Rect, Rgba8, Text, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::afcs::{
    Afcs, AfcsKey, AutopilotStatus, Lateral, Vertical, YawDamperStatus,
};

use super::super::act::{Act, Popup};
use super::super::style::{MODE_BOTTOM, MODE_TOP, flash, flight};
use super::Scene;

#[cfg(test)]
mod tests;

/// Cap height of the letters.
const LETTERS: f32 = 12.5;
/// Room between two words.
const GAP: f32 = 7.0;
/// Widths of the autopilot's part of the box, of the lateral and of the vertical modes'.
const PARTS: [f32; 3] = [60.0, 116.0, 190.0];

/// A word of the box, on a plate of its own while it asks for attention.
struct Word<'a> {
    text: &'a str,
    letters: Rgba8,
    plate: Option<Rgba8>,
}

impl<'a> Word<'a> {
    const fn plain(text: &'a str, letters: Rgba8) -> Self {
        Self {
            text,
            letters,
            plate: None,
        }
    }

    /// Black or white letters on a plate that comes and goes; between, the letters stand in
    /// the plate's colour, so that the word can always be read.
    fn flashing(text: &'a str, letters: Rgba8, plate: Rgba8, now_s: f64) -> Self {
        if flash(now_s) {
            Self {
                text,
                letters,
                plate: Some(plate),
            }
        } else {
            Self::plain(text, plate)
        }
    }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let at = &scene.at;
    let [status_w, lateral_w, vertical_w] = PARTS;
    let width = status_w + lateral_w + vertical_w;
    let bar = Rect::new(at.centre.x - width / 2.0, at.area.y, width, 30.0);
    ui.canvas.layer(LayerId::Annunciation);
    ui.canvas.shade(bar, MODE_TOP, MODE_BOTTOM);
    ui.canvas.rounded(bar, 4.0, None, Some((1.5, Theme::EDGE)));
    ui.hit(bar, Act::Open(Popup::ModeController));
    let afcs = &scene.suite.afcs;
    let left = Rect::new(bar.x, bar.y, status_w, bar.h);
    let middle = Rect::new(left.right(), bar.y, lateral_w, bar.h);
    if afcs.disconnect.is_some() || afcs.yaw_disconnect.is_some() {
        ui.hit(left, Act::Send(Command::Afcs(AfcsKey::Acknowledge)));
    }
    status(ui, afcs, left, scene.now_s);
    for x in [left.right(), middle.right()] {
        let (top, bottom) = (pt(x, bar.y + 6.0), pt(x, bar.bottom() - 6.0));
        ui.canvas.line(top, bottom, 1.5, Theme::WHITE);
    }
    if afcs.director {
        let y = bar.centre().y;
        lateral(ui, afcs, middle.centre(), scene.now_s);
        vertical(ui, afcs, pt(middle.right() + GAP, y), scene.now_s);
    }
}

/// What the autopilot itself does, at the left.
fn status(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, place: Rect, now_s: f64) {
    let (white, black) = (Theme::WHITE, Theme::BLACK);
    let mut words = Vec::new();
    match afcs.status() {
        AutopilotStatus::Testing => words.push(Word {
            text: "PFT",
            letters: black,
            plate: Some(white),
        }),
        AutopilotStatus::Failed => {
            words.push(Word::flashing("AP", white, Theme::RED, now_s));
        }
        AutopilotStatus::NoDirector => words.push(Word {
            text: "AFCS",
            letters: white,
            plate: Some(Theme::RED),
        }),
        AutopilotStatus::Disengaged => {
            words.push(Word::flashing("AP", black, Theme::YELLOW, now_s));
        }
        AutopilotStatus::NoAutopilot => {
            crossed(ui, place.centre());
            return;
        }
        AutopilotStatus::Engaged => words.push(Word::plain("AP", Theme::GREEN)),
        AutopilotStatus::Off => {}
    }
    match afcs.yaw_status() {
        YawDamperStatus::Failed => words.push(Word::flashing("YD", white, Theme::RED, now_s)),
        YawDamperStatus::Disengaged => {
            words.push(Word::flashing("YD", black, Theme::YELLOW, now_s));
        }
        YawDamperStatus::Engaged => words.push(Word::plain("YD", Theme::GREEN)),
        YawDamperStatus::Off => {}
    }
    line_up(ui, place.centre(), Align::Centre, &words);
}

/// The director works without an autopilot to follow it.
fn crossed(ui: &mut Ui<'_, '_, Act>, at: Point) {
    ui.canvas.text(at, flight(LETTERS, Theme::WHITE), "AP");
    let (half_w, half_h) = (15.0, 8.0);
    for slope in [-1.0, 1.0] {
        ui.canvas.line(
            pt(at.x - half_w, at.y - slope * half_h),
            pt(at.x + half_w, at.y + slope * half_h),
            2.5,
            Theme::RED,
        );
    }
}

/// Letters the lateral modes about `at` and returns where they end.
fn lateral(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, at: Point, now_s: f64) -> f32 {
    let mut words = Vec::new();
    if let Some(armed) = afcs.lateral_armed {
        words.push(Word::plain(armed.label(), Theme::WHITE));
    }
    if let Some((lost, _)) = afcs.flashing.lost_lateral {
        words.push(lost_word(lost.label(), now_s));
    }
    let came_by_itself = afcs.flashing.lateral_s > 0.0;
    words.push(active(Lateral::label(afcs.lateral), came_by_itself, now_s));
    line_up(ui, at, Align::Centre, &words)
}

/// Letters the vertical modes from `at` on and returns where they end.
fn vertical(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, at: Point, now_s: f64) -> f32 {
    let mut words = Vec::new();
    if let Some((lost, _)) = afcs.flashing.lost_vertical {
        words.push(lost_word(lost.label(), now_s));
    }
    let came_by_itself = afcs.flashing.vertical_s > 0.0;
    words.push(active(
        Vertical::label(afcs.vertical),
        came_by_itself,
        now_s,
    ));
    let mut x = line_up(ui, at, Align::Left, &words);
    let armed: Vec<Word<'_>> = [afcs.altitude_armed, afcs.path_armed]
        .into_iter()
        .flatten()
        .map(|mode| Word::plain(mode.label(), Theme::WHITE))
        .collect();
    // The vertical speed gives way to what is armed ten seconds after it was changed. The
    // altitude has the place while nothing is armed, and the airspeed always.
    let shown = match afcs.vertical {
        Vertical::VerticalSpeed => afcs.flashing.reference_s > 0.0,
        Vertical::Altitude => armed.is_empty(),
        Vertical::Airspeed => true,
        _ => false,
    };
    if shown {
        x = reference(ui, afcs, pt(x + GAP, at.y));
    }
    if armed.is_empty() || (shown && afcs.vertical != Vertical::Airspeed) {
        return x;
    }
    line_up(ui, pt(x + GAP, at.y), Align::Left, &armed)
}

/// Letters what the vertical mode holds and returns where it ends.
fn reference(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, at: Point) -> f32 {
    let held = &afcs.reference;
    let (value, unit) = match afcs.vertical {
        Vertical::VerticalSpeed => (format!("{:.0}", held.vs_fpm.abs()), "FPM"),
        Vertical::Airspeed => (format!("{:.0}", held.ias_kt), "KT"),
        _ => (format!("{:.0}", held.altitude_ft), "FT"),
    };
    let mut x = at.x;
    if afcs.vertical == Vertical::VerticalSpeed && held.vs_fpm != 0.0 {
        arrow(ui, pt(x + 3.5, at.y), held.vs_fpm > 0.0);
        x += 9.0;
    }
    let digits = flight(10.5, Theme::GREEN).of(GroupId::ApTargets);
    let small = flight(7.5, Theme::GREEN);
    let runs: [(Text, &str); 2] = [(digits, &value), (small, unit)];
    ui.canvas.runs(pt(x, at.y), Align::Left, &runs);
    x + ui.canvas.width(digits, &value) + ui.canvas.width(small, unit)
}

fn arrow(ui: &mut Ui<'_, '_, Act>, at: Point, up: bool) {
    let toward = if up { -1.0 } else { 1.0 };
    let tip = pt(at.x, at.y + toward * 5.5);
    let neck = at.y + toward * 1.0;
    ui.canvas.line(
        pt(at.x, at.y - toward * 5.5),
        pt(at.x, neck),
        2.0,
        Theme::GREEN,
    );
    let head = [tip, pt(at.x - 3.5, neck), pt(at.x + 3.5, neck)];
    ui.canvas.polygon(&head, Theme::GREEN);
}

/// A mode that flies; its plate flashes after it came by itself.
fn active(label: &str, came_by_itself: bool, now_s: f64) -> Word<'_> {
    if came_by_itself {
        Word::flashing(label, Theme::BLACK, Theme::GREEN, now_s)
    } else {
        Word::plain(label, Theme::GREEN)
    }
}

/// A mode that lost what it followed.
fn lost_word(label: &str, now_s: f64) -> Word<'_> {
    Word::flashing(label, Theme::BLACK, Theme::YELLOW, now_s)
}

/// Letters `words` in a row from `at`, or about it, and returns where the row ends.
fn line_up(ui: &mut Ui<'_, '_, Act>, at: Point, align: Align, words: &[Word<'_>]) -> f32 {
    let widths: Vec<f32> = words
        .iter()
        .map(|word| ui.canvas.width(flight(LETTERS, word.letters), word.text))
        .collect();
    let gaps = GAP * words.len().saturating_sub(1) as f32;
    let whole = widths.iter().sum::<f32>() + gaps;
    let start = match align {
        Align::Left => at.x,
        Align::Centre => at.x - whole / 2.0,
        Align::Right => at.x - whole,
    };
    let mut x = start;
    for (word, width) in words.iter().zip(widths) {
        if let Some(plate) = word.plate {
            let ground = Rect::new(x - 2.5, at.y - 10.0, width + 5.0, 20.0);
            ui.canvas.fill(ground, plate);
        }
        let style = flight(LETTERS, word.letters).left();
        ui.canvas.text(pt(x, at.y), style, word.text);
        x += width + GAP;
    }
    start + whole
}
