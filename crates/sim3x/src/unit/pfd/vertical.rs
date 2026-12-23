//! The vertical speed scale, and the vertical deviation left of the altitude tape.

use sim_glass::{GroupId, LayerId, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::afcs::Vertical;
use sim3x_avionics::suite::nav::{Vdi, VerticalKind};
use sim3x_avionics::suite::vnav::{FULL_SCALE_FT, VnavPath};

use super::super::act::Act;
use super::super::style::{PLATE, TAPE, flight};
use super::airspeed::crossed;
use super::{Layout, Scene};

/// Height of the scale at 500, 1000 and 2000 feet per minute, pixels.
const SCALE: [(f64, f32); 4] = [(0.0, 0.0), (500.0, 45.0), (1_000.0, 88.0), (2_000.0, 118.0)];

/// Height of a vertical speed on the scale, up positive.
fn height(fpm: f64) -> f32 {
    let size = fpm.abs().min(2_000.0);
    let below = SCALE.iter().rev().find(|(at, _)| *at <= size);
    let above = SCALE.iter().find(|(at, _)| *at >= size);
    let (Some((a, low)), Some((b, high))) = (below, above) else {
        return 0.0;
    };
    let share = if b > a { (size - a) / (b - a) } else { 0.0 };
    let px = low + (high - low) * share as f32;
    if fpm < 0.0 { -px } else { px }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    speed(ui, scene);
    deviation(ui, scene);
}

fn speed(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let area = scene.at.vertical;
    let middle = scene.at.centre.y;
    ui.canvas.layer(LayerId::Tapes);
    if scene.suite.sensed.air.is_none() {
        crossed(ui, area, "");
        return;
    }
    let notch = [
        pt(area.x, area.y),
        pt(area.right(), area.y),
        pt(area.right(), middle - 22.0),
        pt(area.x + 9.0, middle),
        pt(area.right(), middle + 22.0),
        pt(area.right(), area.bottom()),
        pt(area.x, area.bottom()),
    ];
    let [a, b, c, d, e, f, g] = notch;
    ui.canvas.polygon(&[a, b, c, d, pt(area.x, middle)], TAPE);
    ui.canvas.polygon(&[pt(area.x, middle), d, e, f, g], TAPE);
    for hundreds in 1..=20_u8 {
        // Marks every hundred to a thousand, then at each five hundred.
        if hundreds > 10 && hundreds % 5 != 0 {
            continue;
        }
        let long = if hundreds % 5 == 0 { 9.0 } else { 5.0 };
        for sign in [-1.0, 1.0] {
            let y = middle - height(f64::from(hundreds) * 100.0 * sign);
            ui.canvas.line(
                pt(area.x + 1.0, y),
                pt(area.x + 1.0 + long, y),
                1.5,
                Theme::WHITE,
            );
        }
    }
    for (fpm, label) in [(500.0, ".5"), (1_000.0, "1"), (2_000.0, "2")] {
        for sign in [-1.0, 1.0] {
            let y = middle - height(fpm * sign);
            let style = flight(8.5, Theme::WHITE).of(GroupId::Air);
            ui.canvas.text(pt(area.x + 18.0, y), style, label);
        }
    }
    pointers(ui, scene);
}

/// The vertical speed the director holds, feet per minute.
pub(super) fn held_fpm(suite: &Suite) -> Option<f64> {
    let afcs = &suite.afcs;
    let holds = afcs.director && afcs.vertical == Vertical::VerticalSpeed;
    holds.then_some(afcs.reference.vs_fpm)
}

/// The figure of the vertical speed the director holds, above the scale, with an arrow for
/// up or down: over the figure where the pane ends beside the scale.
fn held(ui: &mut Ui<'_, '_, Act>, at: &Layout, fpm: f64) {
    let scale = at.vertical;
    let [wide, high, size, over] = if at.wide {
        [46.0, 17.0, 9.5, 0.0]
    } else {
        [30.0, 28.0, 8.0, 7.0]
    };
    let plate = Rect::new(scale.x, scale.y - high - 3.0, wide, high);
    ui.canvas.rounded(plate, 4.0, Some(PLATE), None);
    let y = plate.centre().y;
    let style = flight(size, Theme::CYAN).right().of(GroupId::ApTargets);
    let text = format!("{:.0}", fpm.abs());
    let figure = pt(plate.right() - if at.wide { 4.0 } else { 1.5 }, y + over);
    ui.canvas.text(figure, style, &text);
    if fpm == 0.0 {
        return;
    }
    let (y, up) = (y - over, if fpm > 0.0 { 1.0 } else { -1.0 });
    let x = if at.wide {
        plate.x + 8.0
    } else {
        plate.centre().x
    };
    let neck = y - up;
    ui.canvas
        .line(pt(x, y + up * 5.5), pt(x, neck), 2.0, Theme::CYAN);
    let head = [pt(x, y - up * 6.0), pt(x - 3.5, neck), pt(x + 3.5, neck)];
    ui.canvas.polygon(&head, Theme::CYAN);
}

/// The reference, the descent asked for and the speed itself.
fn pointers(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let area = scene.at.vertical;
    let middle = scene.at.centre.y;
    let suite = scene.suite;
    let Some(air) = suite.sensed.air else { return };
    if let Some(fpm) = held_fpm(suite) {
        let y = middle - height(fpm);
        let x = area.x;
        let bug = [
            pt(x, y - 11.0),
            pt(x + 10.0, y - 11.0),
            pt(x + 10.0, y - 5.0),
            pt(x + 5.0, y),
            pt(x + 10.0, y + 5.0),
            pt(x + 10.0, y + 11.0),
            pt(x, y + 11.0),
        ];
        ui.canvas.polygon(&bug, Theme::CYAN);
        held(ui, &scene.at, fpm);
    }
    let descending = |path: &VnavPath| path.shown_above_ft().is_some();
    if let Some(path) = suite.vnav.path.filter(descending) {
        let y = middle - height(path.required_fpm);
        chevron(ui, pt(area.x + 1.0, y));
    }
    let y = middle - height(air.vs_fpm);
    let x = area.x + 3.0;
    // A narrow pane ends beside the scale and would cut the figure off.
    let figured = scene.at.wide && air.vs_fpm.abs() >= 100.0;
    let body = if figured {
        vec![
            pt(x, y),
            pt(x + 9.0, y - 8.0),
            pt(x + 46.0, y - 8.0),
            pt(x + 46.0, y + 8.0),
            pt(x + 9.0, y + 8.0),
        ]
    } else {
        vec![pt(x, y), pt(x + 19.0, y - 9.0), pt(x + 19.0, y + 9.0)]
    };
    if figured {
        ui.canvas
            .edged_polygon(&body, Theme::BLACK, 1.0, Theme::WHITE);
        let style = flight(9.5, Theme::WHITE).of(GroupId::Air);
        let text = format!("{:.0}", (air.vs_fpm / 50.0).round() * 50.0);
        ui.canvas.text(pt(x + 27.0, y), style, &text);
    } else {
        ui.canvas
            .edged_polygon(&body, Theme::WHITE, 1.0, Theme::BLACK);
    }
}

/// An open magenta chevron pointing left.
fn chevron(ui: &mut Ui<'_, '_, Act>, tip: Point) {
    let shape = [
        pt(tip.x + 13.0, tip.y - 10.0),
        tip,
        pt(tip.x + 13.0, tip.y + 10.0),
    ];
    ui.canvas.path(&shape, 3.0, Theme::MAGENTA);
}

/// The deviations from a descent of the plan and from a glide slope or a glidepath, each
/// with its own mark on the one scale.
fn deviation(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let path = suite.vnav.path.and_then(|path| path.shown_above_ft());
    let profile = path.map(|above| -above / FULL_SCALE_FT);
    let signal = suite.nav.vdi;
    if super::unusual(suite) {
        return;
    }
    target(ui, scene);
    if profile.is_none() && signal.is_none() {
        return;
    }
    let middle = scene.at.centre.y;
    let x = scene.at.altitude.x - 17.0;
    ui.canvas.layer(LayerId::Tapes);
    let plate = Rect::centred(pt(x, middle - 9.0), 20.0, 214.0);
    ui.canvas.rounded(plate, 4.0, Some(TAPE), None);
    for dot in [-2.0_f32, -1.0, 1.0, 2.0] {
        ui.canvas
            .ring(pt(x, middle + dot * 40.0), 4.5, 1.8, Theme::WHITE);
    }
    let (letter, colour) = match (signal, profile) {
        (Some(vdi), _) if !vdi.preview => ("G", signal_colour(vdi)),
        (_, Some(_)) => ("V", Theme::MAGENTA),
        _ => ("G", Theme::WHITE),
    };
    let head = pt(x, plate.y + 10.0);
    ui.canvas
        .fill(Rect::centred(head, 18.0, 18.0), Theme::BLACK);
    ui.canvas.text(head, flight(11.0, colour), letter);
    let y = |up: f64| middle - (up as f32).clamp(-1.1, 1.1) * 80.0;
    if let Some(vdi) = signal {
        match vdi.up {
            Some(up) => diamond(ui, pt(x, y(up)), signal_colour(vdi), vdi.preview),
            None => lost(ui, pt(x, middle), vdi.kind),
        }
    }
    if let Some(up) = profile {
        chevron(ui, pt(x - 8.0, y(up)));
    }
}

fn signal_colour(vdi: Vdi) -> Rgba8 {
    match vdi.kind {
        _ if vdi.preview => Theme::WHITE,
        VerticalKind::Glideslope => Theme::GREEN,
        VerticalKind::Glidepath => Theme::MAGENTA,
    }
}

/// The mark of a glide slope or a glidepath; one that is only a preview is small and white.
fn diamond(ui: &mut Ui<'_, '_, Act>, at: Point, colour: Rgba8, preview: bool) {
    let half = if preview { 6.0 } else { 9.0 };
    let shape = [
        pt(at.x, at.y - half),
        pt(at.x + half - 1.0, at.y),
        pt(at.x, at.y + half),
        pt(at.x - half + 1.0, at.y),
    ];
    ui.canvas.edged_polygon(&shape, colour, 1.0, Theme::BLACK);
}

/// The words for guidance that ought to be there.
fn lost(ui: &mut Ui<'_, '_, Act>, at: Point, kind: VerticalKind) {
    let words = match kind {
        VerticalKind::Glideslope => "NO\nGS",
        VerticalKind::Glidepath => "NO\nGP",
    };
    let plate = Rect::centred(at, 22.0, 30.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.lines(plate, words, flight(8.5, Theme::YELLOW));
}

/// The altitude a vertical profile descends to, over the selected altitude.
fn target(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let Some(path) = scene.suite.vnav.path else {
        return;
    };
    let tape = scene.at.altitude;
    let plate = Rect::new(tape.x + 14.0, tape.y - 52.0, tape.w - 14.0, 20.0);
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
    let text = format!("{:.0}", path.target_ft);
    ui.canvas.runs(
        pt(plate.right() - 6.0, plate.centre().y),
        sim_glass::Align::Right,
        &[
            (flight(12.0, Theme::MAGENTA).of(GroupId::Nav), &text),
            (flight(8.0, Theme::MAGENTA), "FT"),
        ],
    );
}
