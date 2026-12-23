//! The altitude tape, with the selected altitude above it and the altimeter setting
//! below.

use sim_glass::{Align, GroupId, LayerId, Rect, Theme, Ui, pt};

use sim3x_avionics::suite::selections::STANDARD_INHG;

use super::super::act::{Act, Entry};
use super::super::drum;
use super::super::style::{PLATE, PLATE_EDGE, TAPE, flash, flight};
use super::Scene;
use super::airspeed::{failed, lit};

/// Pixels a foot takes.
const PX_PER_FT: f32 = 0.6;
/// Hectopascals in an inch of mercury.
pub(crate) const HPA_PER_INHG: f64 = 33.863_9;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.altitude;
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas.fill(tape, TAPE);
    selected(ui, scene);
    setting(ui, scene);
    let suite = scene.suite;
    let Some(altitude) = suite.flight.altitude_ft else {
        failed(ui, tape, "ALTITUDE\nFAIL");
        return;
    };
    let middle = scene.at.centre.y;
    let y = |ft: f64| middle - (ft - altitude) as f32 * PX_PER_FT;
    ui.canvas.clipped(tape, |c| {
        let first = ((altitude - 260.0) / 20.0).floor() * 20.0;
        for step in 0..28_u8 {
            let ft = first + f64::from(step) * 20.0;
            let at = y(ft);
            let hundred = (ft / 100.0 - (ft / 100.0).round()).abs() < 0.01;
            let long = if hundred { 13.0 } else { 7.0 };
            c.line(pt(tape.x, at), pt(tape.x + long, at), 2.0, Theme::WHITE);
            if !hundred {
                continue;
            }
            let thousands = (ft.abs() / 1_000.0).floor();
            let rest = ft.abs() - thousands * 1_000.0;
            let front = match (ft < 0.0, thousands >= 1.0) {
                (true, true) => format!("-{thousands:.0}"),
                (true, false) => "-".to_owned(),
                (false, true) => format!("{thousands:.0}"),
                (false, false) => String::new(),
            };
            let back = if thousands >= 1.0 {
                format!("{rest:03.0}")
            } else {
                format!("{rest:.0}")
            };
            let style = flight(14.0, Theme::WHITE).of(GroupId::Altitude);
            c.runs(
                pt(tape.x + 20.0, at),
                Align::Left,
                &[(style, &front), (style.sized(11.0), &back)],
            );
        }
    });
    ground(ui, scene, &y);
    trend(ui, scene);
    bug(ui, scene, y(suite.selections.altitude_ft));
    minimums(ui, scene, &y);
    pointer(ui, scene, altitude);
}

/// The hatched ground on the tape, near it.
fn ground(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, y: &impl Fn(f64) -> f32) {
    let tape = scene.at.altitude;
    let flight_data = &scene.suite.flight;
    let (Some(altitude), Some(above)) = (flight_data.altitude_ft, flight_data.above_ground_ft)
    else {
        return;
    };
    let top = y(altitude - above);
    if top >= tape.bottom() {
        return;
    }
    let soil = Rect::new(
        tape.x,
        top.max(tape.y),
        tape.w,
        tape.bottom() - top.max(tape.y),
    );
    ui.canvas.clipped(soil, |c| {
        c.fill(soil, sim_glass::Rgba8::rgba(104, 70, 28, 190));
        c.line(
            pt(soil.x, top),
            pt(soil.right(), top),
            3.0,
            sim_glass::Rgba8::rgb(214, 150, 70),
        );
        let mut x = soil.x - soil.h;
        while x < soil.right() {
            c.line(
                pt(x, soil.bottom()),
                pt(x + soil.h, soil.y),
                1.0,
                sim_glass::Rgba8::rgb(168, 116, 52),
            );
            x += 14.0;
        }
    });
}

/// Where the altitude will be in six seconds.
fn trend(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.altitude;
    let vs = scene.suite.sensed.air.map_or(0.0, |air| air.vs_fpm);
    let reach = (vs / 10.0) as f32 * PX_PER_FT;
    if reach.abs() < 4.0 {
        return;
    }
    let middle = scene.at.centre.y;
    let reach = reach.clamp(-(tape.bottom() - middle), middle - tape.y);
    let bar = Rect::new(tape.x - 6.0, middle - reach.max(0.0), 5.0, reach.abs());
    ui.canvas.fill(bar, Theme::MAGENTA);
}

fn bug(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, at: f32) {
    let tape = scene.at.altitude;
    let y = at.clamp(tape.y, tape.bottom());
    let x = tape.x;
    let shape = [
        pt(x + 2.0, y - 15.0),
        pt(x + 14.0, y - 15.0),
        pt(x + 14.0, y - 7.0),
        pt(x + 8.0, y),
        pt(x + 14.0, y + 7.0),
        pt(x + 14.0, y + 15.0),
        pt(x + 2.0, y + 15.0),
    ];
    ui.canvas.clipped(tape, |c| {
        c.edged_polygon(&shape, Theme::CYAN, 1.0, Theme::BLACK);
    });
}

fn minimums(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, y: &impl Fn(f64) -> f32) {
    let Some(minimums) = scene.suite.selections.minimums_ft else {
        return;
    };
    let tape = scene.at.altitude;
    let at = y(minimums);
    if at < tape.y || at > tape.bottom() {
        return;
    }
    let colour = if scene.suite.alerts.at_minimums {
        Theme::YELLOW
    } else {
        Theme::CYAN
    };
    let x = tape.x;
    let bracket = [
        pt(x + 10.0, at - 18.0),
        pt(x + 10.0, at - 7.0),
        pt(x + 3.0, at),
        pt(x + 10.0, at + 7.0),
        pt(x + 10.0, at + 18.0),
    ];
    ui.canvas.path(&bracket, 3.0, colour);
}

fn pointer(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, altitude: f64) {
    let tape = scene.at.altitude;
    let y = scene.at.centre.y;
    let (left, right) = (tape.x + 14.0, tape.right() - 1.0);
    let split = right - 30.0;
    let body = [
        pt(tape.x + 5.0, y),
        pt(left, y - 7.0),
        pt(left, y - 16.0),
        pt(split, y - 16.0),
        pt(split, y - 26.0),
        pt(right, y - 26.0),
        pt(right, y + 26.0),
        pt(split, y + 26.0),
        pt(split, y + 16.0),
        pt(left, y + 16.0),
        pt(left, y + 7.0),
    ];
    ui.canvas
        .edged_polygon(&body, Theme::BLACK, 1.0, PLATE_EDGE);
    let deviated = scene.suite.alerts.altitude.deviated();
    let colour = if deviated {
        Theme::YELLOW
    } else {
        Theme::WHITE
    };
    let style = flight(18.0, colour).of(GroupId::Altitude);
    drum::altitude(
        ui.canvas,
        Rect::new(left, y - 16.0, split - left - 1.0, 32.0),
        Rect::new(split + 1.0, y - 25.0, right - split - 2.0, 50.0),
        [style, style.sized(15.0)],
        altitude,
    );
}

/// The selected altitude. It flashes as it is approached and when it is left.
fn selected(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.altitude;
    let suite = scene.suite;
    let plate = Rect::new(tape.x, tape.y - 28.0, tape.w, 28.0);
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.5, Theme::EDGE)));
    ui.hit(plate, Act::Enter(Entry::Altitude));
    let y = plate.centre().y;
    let mark = [
        pt(plate.x + 6.0, y - 9.0),
        pt(plate.x + 15.0, y - 9.0),
        pt(plate.x + 10.0, y),
        pt(plate.x + 15.0, y + 9.0),
        pt(plate.x + 6.0, y + 9.0),
    ];
    ui.canvas.polygon(&mark, Theme::CYAN);
    let alerter = &suite.alerts.altitude;
    if lit(scene.now_s, alerter.flash_s) {
        let colour = if alerter.deviated() {
            Theme::YELLOW
        } else {
            Theme::CYAN
        };
        let ft = suite.selections.altitude_ft;
        let thousands = (ft / 1_000.0).floor();
        let front = if thousands >= 1.0 {
            format!("{thousands:.0}")
        } else {
            String::new()
        };
        let rest = ft - thousands.max(0.0) * 1_000.0;
        let back = if thousands >= 1.0 {
            format!("{rest:03.0}")
        } else {
            format!("{rest:.0}")
        };
        let style = flight(14.0, colour).of(GroupId::Selections);
        ui.canvas.runs(
            pt(plate.right() - 5.0, y),
            Align::Right,
            &[
                (style, &front),
                (style.sized(11.5), &back),
                (flight(8.0, colour), "FT"),
            ],
        );
    }
    marker_beacon(ui, scene, plate);
}

/// The marker beacon, left of the selected altitude.
fn marker_beacon(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, plate: Rect) {
    let Some(marker) = scene.suite.sensed.marker else {
        return;
    };
    if !flash(scene.now_s * 2.0) {
        return;
    }
    let (ground, letter) = match marker {
        0 => (sim_glass::Rgba8::rgb(40, 90, 230), "O"),
        1 => (sim_glass::Rgba8::rgb(240, 160, 0), "M"),
        _ => (Theme::WHITE, "I"),
    };
    let body = Rect::new(plate.x - 30.0, plate.y + 2.0, 24.0, 24.0);
    ui.canvas.fill(body, ground);
    ui.canvas
        .text(body.centre(), flight(13.0, Theme::BLACK), letter);
}

/// The altimeter setting.
fn setting(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let tape = scene.at.altitude;
    let suite = scene.suite;
    let plate = Rect::new(tape.x, tape.bottom(), tape.w, 30.0);
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.5, Theme::EDGE)));
    ui.hit(plate, Act::Enter(Entry::Baro));
    let inhg = suite.selections.baro_inhg;
    let centre = plate.centre();
    let style = flight(13.0, Theme::CYAN).of(GroupId::Air);
    if (inhg - STANDARD_INHG).abs() < 0.001 && suite.flight.altitude_ft > Some(17_500.0) {
        ui.canvas
            .text(centre, flight(13.0, Theme::CYAN), "STD BARO");
    } else if suite.settings.units.hectopascals {
        let text = format!("{:.0}", inhg * HPA_PER_INHG);
        let unit = flight(8.0, Theme::CYAN);
        ui.canvas
            .runs(centre, Align::Centre, &[(style, &text), (unit, "HPA")]);
    } else {
        let text = format!("{inhg:.2}");
        let unit = flight(8.0, Theme::CYAN);
        ui.canvas
            .runs(centre, Align::Centre, &[(style, &text), (unit, "IN")]);
    }
}
