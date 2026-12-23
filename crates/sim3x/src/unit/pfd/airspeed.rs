//! The airspeed tape.

use sim_glass::{Align, GroupId, LayerId, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::aircraft::SpeedMarks;
use sim3x_avionics::suite::afcs::Vertical;

use super::super::act::Act;
use super::super::drum;
use super::super::style::{PLATE, PLATE_EDGE, TAPE, flash, flight};
use super::Scene;

/// Pixels a knot takes.
const PX_PER_KT: f32 = 4.05;
/// Below this the airspeed is not known, knots; the scale begins with it.
const ALIVE_KT: f64 = 30.0;
/// Where the scale rests while there is no airspeed, knots.
const RESTS_KT: f64 = 23.0;
/// Height of a line of the reference speeds listed on the scale.
const LISTED_PX: f32 = 17.0;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.airspeed;
    let suite = scene.suite;
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas.fill(tape, TAPE);
    let tas = suite.flight.tas_kt.map(|kt| format!("{kt:.0}"));
    readout(
        ui,
        Rect::new(tape.x, tape.y - 28.0, tape.w, 28.0),
        "TAS",
        tas,
        Theme::WHITE,
    );
    let ground = suite
        .sensed
        .gps
        .map(|fix| format!("{:.0}", fix.ground_speed_kt));
    let below = Rect::new(tape.x, tape.bottom(), tape.w, 28.0);
    readout(ui, below, "GS", ground, Theme::MAGENTA);
    let middle = scene.at.centre.y;
    let Some(air) = suite.sensed.air else {
        failed(ui, tape, "AIRSPEED\nFAIL");
        return;
    };
    let ias = air.ias_kt;
    let shown = ias.max(RESTS_KT);
    let y = |kt: f64| middle - (kt - shown) as f32 * PX_PER_KT;
    let speeds = &suite.aircraft.speeds;
    let edge = tape.right();
    ui.canvas.clipped(tape, |c| {
        for (from, to, colour, half) in bands(speeds) {
            let strip = Rect::new(
                if half { edge - 5.0 } else { edge - 9.0 },
                y(to),
                if half { 5.0 } else { 9.0 },
                y(from) - y(to),
            );
            c.fill(strip, colour);
        }
        let first = (((shown - 40.0) / 5.0).floor() * 5.0).max(ALIVE_KT) as i32;
        for step in 0..18 {
            let kt = first + step * 5;
            let at = y(f64::from(kt));
            let long = if kt % 10 == 0 { 15.0 } else { 9.0 };
            let ticks = pt(edge - 9.0 - long, at);
            c.line(ticks, pt(edge - 9.0, at), 2.0, Theme::WHITE);
            if kt % 10 == 0 {
                let style = flight(14.0, Theme::WHITE).right().of(GroupId::Air);
                c.text(pt(edge - 30.0, at), style, &kt.to_string());
            }
        }
    });
    barber(ui, scene, y(speeds.never_exceed_kt));
    trend(ui, scene, ias);
    if ias < ALIVE_KT {
        listed(ui, scene);
    } else {
        flags(ui, scene, &y);
    }
    reference(ui, scene, &y);
    pointer(ui, scene, ias);
}

/// The coloured ranges: from, to, colour, and whether it is only half as wide.
fn bands(speeds: &SpeedMarks) -> [(f64, f64, Rgba8, bool); 5] {
    let red = (0.0, speeds.stall_flaps_kt, Theme::RED, false);
    let white = (
        speeds.stall_flaps_kt,
        speeds.full_flaps_kt,
        Theme::WHITE,
        false,
    );
    let green = (
        speeds.stall_clean_kt,
        speeds.full_flaps_kt,
        Theme::GREEN,
        true,
    );
    let clean = (
        speeds.full_flaps_kt,
        speeds.rough_air_kt,
        Theme::GREEN,
        false,
    );
    let yellow = (
        speeds.rough_air_kt,
        speeds.never_exceed_kt,
        Theme::YELLOW,
        false,
    );
    [red, white, green, clean, yellow]
}

/// The striped range above the never-exceed speed.
fn barber(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, limit_y: f32) {
    let tape = scene.at.airspeed;
    if limit_y <= tape.y {
        return;
    }
    let strip = Rect::new(
        tape.right() - 9.0,
        tape.y,
        9.0,
        limit_y.min(tape.bottom()) - tape.y,
    );
    ui.canvas.clipped(strip, |c| {
        c.fill(strip, Theme::RED);
        let mut y = limit_y;
        while y > strip.y - 10.0 {
            let stripe = [
                pt(strip.x, y),
                pt(strip.right(), y - 9.0),
                pt(strip.right(), y - 16.0),
                pt(strip.x, y - 7.0),
            ];
            c.polygon(&stripe, Theme::WHITE);
            y -= 16.0;
        }
    });
}

fn trend(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, ias: f64) {
    let ahead = scene.suite.flight.airspeed_trend_kt() as f32;
    if ias < ALIVE_KT || ahead.abs() < 1.0 {
        return;
    }
    let tape = scene.at.airspeed;
    let middle = scene.at.centre.y;
    let reach = (ahead * PX_PER_KT).clamp(-(tape.bottom() - middle), middle - tape.y);
    let bar = Rect::new(
        tape.right() + 1.0,
        middle - reach.max(0.0),
        5.0,
        reach.abs(),
    );
    ui.canvas.fill(bar, Theme::MAGENTA);
}

/// The lettered flags of the reference speeds, each at its place on the scale.
fn flags(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, y: &impl Fn(f64) -> f32) {
    let tape = scene.at.airspeed;
    let suite = scene.suite;
    for flag in &suite.aircraft.flags {
        let at = y(flag.kt);
        if at < tape.y || at > tape.bottom() {
            continue;
        }
        lettered(ui, pt(tape.right() + 6.0, at), flag.letter);
    }
}

fn lettered(ui: &mut Ui<'_, '_, Act>, tip: Point, letter: char) {
    let body = [
        tip,
        pt(tip.x + 6.0, tip.y - 8.0),
        pt(tip.x + 24.0, tip.y - 8.0),
        pt(tip.x + 24.0, tip.y + 8.0),
        pt(tip.x + 6.0, tip.y + 8.0),
    ];
    ui.canvas.polygon(&body, Theme::BLACK);
    let style = flight(9.0, Theme::CYAN);
    ui.canvas
        .text(pt(tip.x + 14.0, tip.y), style, &letter.to_string());
}

/// The reference speeds with their values, the fastest first, while there is no airspeed
/// to show them beside.
fn listed(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.airspeed;
    let mut flags: Vec<_> = scene.suite.aircraft.flags.iter().collect();
    flags.sort_by(|a, b| b.kt.total_cmp(&a.kt));
    let first = tape.bottom() - (flags.len() as f32 - 0.5) * LISTED_PX - 3.0;
    for (index, flag) in flags.into_iter().enumerate() {
        let y = first + index as f32 * LISTED_PX;
        let style = flight(11.0, Theme::CYAN).right();
        let right = tape.right() - 34.0;
        ui.canvas
            .text(pt(right, y), style, &format!("{:.0}", flag.kt));
        lettered(ui, pt(right + 3.0, y), flag.letter);
    }
}

/// The airspeed the director holds, knots.
pub(super) fn held_kt(suite: &Suite) -> Option<f64> {
    let afcs = &suite.afcs;
    let holds = afcs.director && afcs.vertical == Vertical::Airspeed;
    holds.then_some(afcs.reference.ias_kt)
}

/// The airspeed the director holds: a bug on the scale, and its figure above.
fn reference(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, y: &impl Fn(f64) -> f32) {
    let tape = scene.at.airspeed;
    if let Some(held) = held_kt(scene.suite) {
        let at = y(held).clamp(tape.y, tape.bottom());
        let edge = tape.right();
        let bug = [
            pt(edge - 8.0, at),
            pt(edge, at - 7.0),
            pt(edge, at - 14.0),
            pt(edge + 6.0, at - 14.0),
            pt(edge + 6.0, at + 14.0),
            pt(edge, at + 14.0),
            pt(edge, at + 7.0),
        ];
        ui.canvas.polygon(&bug, Theme::CYAN);
        let above = Rect::new(tape.x, tape.y - 48.0, 84.0, 18.0);
        ui.canvas.rounded(above, 4.0, Some(PLATE), None);
        let text = format!("{held:.0}");
        let style = flight(12.0, Theme::CYAN).of(GroupId::ApTargets);
        let runs = [(style, text.as_str()), (flight(8.0, Theme::CYAN), "KT")];
        ui.canvas.runs(
            pt(above.right() - 5.0, above.centre().y),
            Align::Right,
            &runs,
        );
    }
}

fn pointer(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, ias: f64) {
    let tape = scene.at.airspeed;
    let middle = scene.at.centre.y;
    let limit = scene.suite.aircraft.speeds.never_exceed_kt;
    let ahead = ias + scene.suite.flight.airspeed_trend_kt();
    let (ground, colour) = if ias >= limit {
        (Theme::RED, Theme::WHITE)
    } else if ahead > limit {
        (Theme::BLACK, Theme::YELLOW)
    } else {
        (Theme::BLACK, Theme::WHITE)
    };
    let body = [
        pt(tape.x + 6.0, middle - 16.0),
        pt(tape.right() - 38.0, middle - 16.0),
        pt(tape.right() - 38.0, middle - 26.0),
        pt(tape.right() - 18.0, middle - 26.0),
        pt(tape.right() - 18.0, middle - 6.0),
        pt(tape.right() - 9.0, middle),
        pt(tape.right() - 18.0, middle + 6.0),
        pt(tape.right() - 18.0, middle + 26.0),
        pt(tape.right() - 38.0, middle + 26.0),
        pt(tape.right() - 38.0, middle + 16.0),
        pt(tape.x + 6.0, middle + 16.0),
    ];
    ui.canvas.edged_polygon(&body, ground, 1.0, PLATE_EDGE);
    let style = flight(19.0, colour).of(GroupId::Air);
    let tail = Rect::new(tape.right() - 37.0, middle - 25.0, 18.0, 50.0);
    if ias < ALIVE_KT {
        let dashes = flight(19.0, colour);
        ui.canvas.text(pt(tape.x + 46.0, middle), dashes, "--");
        return;
    }
    let head = Rect::new(tape.x + 6.0, middle - 16.0, tail.x - tape.x - 7.0, 32.0);
    drum::units(ui.canvas, head, tail, style, ias);
}

/// A small readout with its unit, above or below a tape.
fn readout(
    ui: &mut Ui<'_, '_, Act>,
    plate: Rect,
    name: &str,
    value: Option<String>,
    colour: Rgba8,
) {
    let Some(value) = value else {
        crossed(ui, plate, name);
        return;
    };
    ui.canvas.rounded(plate, 4.0, Some(PLATE), None);
    let y = plate.centre().y;
    ui.canvas.text(
        pt(plate.x + 5.0, y),
        flight(10.5, Theme::LABEL).left(),
        name,
    );
    let style = flight(13.0, colour).of(GroupId::Air);
    ui.canvas.runs(
        pt(plate.right() - 5.0, y),
        Align::Right,
        &[(style, &value), (flight(9.0, colour), "KT")],
    );
}

/// The cross over an instrument that has no data, with its name.
pub(super) fn failed(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    crossed(ui, area, "");
    ui.canvas.layer(LayerId::Failure);
    let centre = area.centre();
    if area.h > 2.0 * area.w {
        // Down a tape each word is a column.
        for (word, x) in words.lines().zip([-16.0_f32, 16.0]) {
            for (index, letter) in (0_u8..).zip(word.chars()) {
                let at = pt(centre.x + x, area.y + 62.0 + f32::from(index) * 20.0);
                let style = flight(15.0, Theme::YELLOW);
                ui.canvas.text(at, style, letter.encode_utf8(&mut [0; 4]));
            }
        }
    } else {
        let plate = Rect::centred(centre, area.w.min(92.0), 40.0);
        ui.canvas.fill(plate, Theme::BLACK);
        ui.lines(plate.inset(3.0), words, flight(11.0, Theme::YELLOW));
    }
    ui.canvas.layer(LayerId::Annunciation);
}

/// A red cross on dark red, with the name of what is lost across it.
pub(in crate::unit) fn crossed(ui: &mut Ui<'_, '_, Act>, area: Rect, name: &str) {
    ui.canvas.layer(LayerId::Failure);
    ui.canvas.fill(area, super::FAILED);
    let wide = if area.w.min(area.h) < 40.0 { 2.5 } else { 4.0 };
    cross(ui, area, wide);
    let style = flight(12.5, Theme::YELLOW);
    ui.canvas.text(area.centre(), style, name);
    ui.canvas.layer(LayerId::Annunciation);
}

/// A red cross from corner to corner of `area`.
pub(super) fn cross(ui: &mut Ui<'_, '_, Act>, area: Rect, wide: f32) {
    let (left, right) = (area.x + 2.0, area.right() - 2.0);
    let (top, bottom) = (area.y + 2.0, area.bottom() - 2.0);
    for (a, b) in [(left, right), (right, left)] {
        ui.canvas.line(pt(a, top), pt(b, bottom), wide, Theme::RED);
    }
}

/// Whether a caution that flashes until something changes is lit.
pub(super) fn lit(now_s: f64, left_s: f64) -> bool {
    left_s <= 0.0 || flash(now_s * 2.0)
}
