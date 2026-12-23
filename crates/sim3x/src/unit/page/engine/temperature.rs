//! The temperatures of the cylinders, and what lean assist says of them.

use sim_glass::{Canvas, GroupId, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::aircraft::{BandKind, EngineLimits};
use sim3x_avionics::suite::engine::LeanAssist;

use super::super::super::View;
use super::super::super::act::Act;
use super::super::super::eis::{PEAK, band_colour, cross, delta, deviation, judged};
use super::super::super::style::bold;

/// A cylinder whose peak has not been found.
const COLUMN: Rgba8 = Rgba8::rgb(38, 170, 52);
/// The letters of a peak.
const FAINT: Rgba8 = Rgba8::rgb(158, 164, 170);

/// One cylinder of the graph.
struct Cylinder {
    /// The middle and the width of its column.
    x: f32,
    wide: f32,
    index: usize,
    egt_f: Option<f64>,
    cht_f: Option<f64>,
    peak_f: Option<f64>,
}

/// The exhaust temperatures as columns with a line for each head's, and with lean assist
/// on, how far each is from its peak.
pub(crate) fn cylinders(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let limits = &view.suite.aircraft.engine;
    let sensors = &view.suite.sensed.engine;
    let lean = view.suite.engine.lean.as_ref();
    let label = bold(10.5, Theme::WHITE);
    let plot = Rect::new(area.x + 40.0, area.y + 34.0, area.w - 78.0, area.h - 66.0);
    let c = &mut *ui.canvas;
    c.text(pt(area.x + 2.0, area.y + 10.0), label.left(), "CHT");
    c.text(pt(area.right() - 2.0, area.y + 10.0), label.right(), "°F");
    scale(c, plot, limits);
    let foot = plot.bottom() + 16.0;
    let right = pt(area.right() - 2.0, foot);
    if lean.is_some() {
        let style = label.coloured(PEAK);
        c.text(pt(area.x + 2.0, foot), style.left(), "LEAN");
        let name = delta(c, pt(right.x - 36.0, foot), 10.5);
        c.text(pt(name, foot), style.left(), "EGT");
    } else {
        c.text(right, label.right(), "EGT");
    }
    let wide = plot.w / sensors.egt_f.len() as f32;
    let readings = sensors.egt_f.iter().zip(&sensors.cht_f).enumerate();
    for (index, (egt, cht)) in readings {
        let cylinder = Cylinder {
            x: plot.x + wide * (index as f32 + 0.5),
            wide,
            index,
            egt_f: *egt,
            cht_f: *cht,
            peak_f: lean.and_then(|lean| lean.cylinders.get(index)?.peak_f),
        };
        column(c, plot, limits, &cylinder);
        heads(c, (plot, area.y + 10.0), limits, &cylinder, view.now_s);
        exhaust(c, foot, limits, &cylinder, lean, view.now_s);
    }
    let axes = [
        pt(plot.x, plot.y),
        pt(plot.x, plot.bottom()),
        pt(plot.right(), plot.bottom()),
    ];
    c.path(&axes, 1.2, Theme::RULE);
}

/// The bands of the heads' temperature beside the graph, and its limit across it.
fn scale(c: &mut Canvas<'_>, plot: Rect, limits: &EngineLimits) {
    let y = |v: f64| plot.bottom() - plot.h * limits.cht.fraction(v) as f32;
    for band in &limits.cht.bands {
        let (from, to) = (y(band.from), y(band.to));
        let part = Rect::new(plot.x - 14.0, to, 7.0, from - to);
        c.fill(part, band_colour(band.kind));
        if band.kind == BandKind::Warning {
            c.line(pt(plot.x, from), pt(plot.right(), from), 1.5, Theme::RED);
        }
    }
}

/// The exhaust temperature as a column, in the outline of its peak.
fn column(c: &mut Canvas<'_>, plot: Rect, limits: &EngineLimits, cylinder: &Cylinder) {
    let (x, half) = (cylinder.x, cylinder.wide * 0.34);
    let up_to = |v: f64| {
        let top = plot.bottom() - plot.h * limits.egt.fraction(v) as f32;
        Rect::new(x - half, top, half * 2.0, plot.bottom() - top)
    };
    if let Some(egt) = cylinder.egt_f {
        let peaked = cylinder.peak_f.is_some();
        c.fill(up_to(egt), if peaked { PEAK } else { COLUMN });
    } else {
        cross(
            c,
            Rect::new(x - half, plot.y + 8.0, half * 2.0, plot.h - 32.0),
        );
    }
    if let Some(peak) = cylinder.peak_f {
        let outline = up_to(peak);
        c.frame(outline, 1.2, PEAK);
        let at = pt(x, outline.y - 8.0);
        c.text(at, bold(9.5, FAINT), &format!("{peak:.0}"));
    }
    let number = (cylinder.index + 1).to_string();
    let at = pt(x, plot.bottom() - 9.0);
    c.text(at, bold(9.5, Theme::BLACK), &number);
}

/// The temperature of the cylinder's head: a line on the graph and its figure above.
fn heads(
    c: &mut Canvas<'_>,
    (plot, top): (Rect, f32),
    limits: &EngineLimits,
    cylinder: &Cylinder,
    now_s: f64,
) {
    let (x, half) = (cylinder.x, cylinder.wide * 0.42);
    let Some(cht) = cylinder.cht_f else {
        cross(c, Rect::centred(pt(x, top), 24.0, 14.0));
        return;
    };
    let y = plot.bottom() - plot.h * limits.cht.fraction(cht) as f32;
    c.path(&[pt(x - half, y), pt(x + half, y)], 4.0, Theme::WHITE);
    let (colour, hidden) = judged(&limits.cht, cht, now_s);
    if !hidden {
        let style = bold(10.5, colour).of(GroupId::Engine);
        c.text(pt(x, top), style, &format!("{cht:.0}"));
    }
}

/// The exhaust temperature beneath a column, or how far it is from its peak: the first to
/// peak stands in a solid box and the last in a hollow one.
fn exhaust(
    c: &mut Canvas<'_>,
    y: f32,
    limits: &EngineLimits,
    cylinder: &Cylinder,
    lean: Option<&LeanAssist>,
    now_s: f64,
) {
    let at = pt(cylinder.x, y);
    let Some(egt) = cylinder.egt_f else {
        cross(c, Rect::centred(at, 24.0, 14.0));
        return;
    };
    let (Some(lean), Some(peak)) = (lean, cylinder.peak_f) else {
        let (colour, hidden) = judged(&limits.egt, egt, now_s);
        if !hidden {
            let style = bold(10.5, colour).of(GroupId::Engine);
            c.text(at, style, &format!("{egt:.0}"));
        }
        return;
    };
    let is = |which: Option<u8>| which.is_some_and(|which| usize::from(which) == cylinder.index);
    let plate = Rect::centred(at, cylinder.wide * 0.76, 17.0);
    let style = bold(10.5, PEAK).of(GroupId::Engine);
    let text = deviation(egt - peak);
    if is(lean.first()) {
        c.fill(plate, PEAK);
        c.text(at, style.coloured(Theme::BLACK), &text);
        return;
    }
    if is(lean.last()) {
        c.frame(plate, 1.5, PEAK);
    }
    c.text(at, style, &text);
}
