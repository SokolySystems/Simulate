//! The airspeed tape.

use sim_glass::{Align, GroupId, LayerId, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::aircraft::SpeedMarks;

use super::super::act::Act;
use super::super::drum;
use super::super::style::{PLATE, PLATE_EDGE, TAPE, flash, flight};
use super::Scene;

/// Pixels a knot takes.
const PX_PER_KT: f32 = 4.05;
/// Below this the airspeed is not known, knots.
const ALIVE_KT: f64 = 20.0;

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
    let y = |kt: f64| middle - (kt - ias) as f32 * PX_PER_KT;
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
        let first = (((ias - 40.0) / 5.0).floor() * 5.0).max(20.0) as i32;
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
    flags(ui, scene, &y);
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

/// The lettered flags of the reference speeds, and the director's airspeed reference.
fn flags(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, y: &impl Fn(f64) -> f32) {
    let tape = scene.at.airspeed;
    let suite = scene.suite;
    for flag in &suite.aircraft.flags {
        let at = y(flag.kt);
        if at < tape.y || at > tape.bottom() {
            continue;
        }
        let left = tape.right() + 6.0;
        let body = [
            pt(left, at),
            pt(left + 6.0, at - 8.0),
            pt(left + 24.0, at - 8.0),
            pt(left + 24.0, at + 8.0),
            pt(left + 6.0, at + 8.0),
        ];
        ui.canvas.polygon(&body, Theme::BLACK);
        let letter = flag.letter.to_string();
        ui.canvas
            .text(pt(left + 14.0, at), flight(9.0, Theme::CYAN), &letter);
    }
    if suite.afcs.director && suite.afcs.vertical == sim3x_avionics::suite::afcs::Vertical::Airspeed
    {
        let at = y(suite.afcs.reference.ias_kt).clamp(tape.y, tape.bottom());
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
        ui.canvas.text(pt(tape.x + 46.0, middle), dashes, "---");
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
    ui.canvas.rounded(plate, 4.0, Some(PLATE), None);
    let y = plate.centre().y;
    ui.canvas.text(
        pt(plate.x + 5.0, y),
        flight(10.5, Theme::LABEL).left(),
        name,
    );
    let (text, style) = match &value {
        Some(value) => (value.as_str(), flight(13.0, colour).of(GroupId::Air)),
        None => ("---", flight(13.0, colour)),
    };
    ui.canvas.runs(
        pt(plate.right() - 5.0, y),
        Align::Right,
        &[(style, text), (flight(9.0, colour), "KT")],
    );
}

/// The cross over an instrument that has no data.
pub(super) fn failed(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    ui.canvas.layer(LayerId::Failure);
    ui.canvas.line(
        pt(area.x, area.y),
        pt(area.right(), area.bottom()),
        4.0,
        Theme::RED,
    );
    ui.canvas.line(
        pt(area.right(), area.y),
        pt(area.x, area.bottom()),
        4.0,
        Theme::RED,
    );
    let plate = Rect::centred(area.centre(), area.w.min(92.0), 40.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.lines(plate.inset(3.0), words, flight(11.0, Theme::YELLOW));
    ui.canvas.layer(LayerId::Annunciation);
}

/// Whether a caution that flashes until something changes is lit.
pub(super) fn lit(now_s: f64, left_s: f64) -> bool {
    left_s <= 0.0 || flash(now_s * 2.0)
}
