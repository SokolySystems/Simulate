//! The engine page: every gauge the strip has no room for, and the fuel computer.

mod fuel;
mod temperature;

pub(crate) use temperature::cylinders;

use sim_glass::{ButtonLook, Canvas, GroupId, Rect, Theme, Ui, pt};

use sim3x_avionics::aircraft::Gauge;
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::engine::EngineCommand;

use super::super::View;
use super::super::act::{Act, Popup, Tabs, Tool};
use super::super::eis::{band_colour, cross, judged, line};
use super::super::forms::{self, Row};
use super::super::style::bold;

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let names = ["Main", "Fuel Calculator"];
    let body = forms::tabs(ui, view.state, area.inset(4.0), Tabs::Engine, &names);
    if view.state.tab(Tabs::Engine) == 0 {
        main(ui, view, body);
    } else {
        fuel::draw(ui, view, body);
    }
}

fn main(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let engine = &view.suite.engine;
    let sensors = &view.suite.sensed.engine;
    let limits = &view.suite.aircraft.engine;
    let (upper, lower) = area.split_top(area.h - 124.0);
    let (left, right) = upper.split_left(upper.w * 0.54);
    let inside = forms::group(ui, left.inset(2.0), "Temperature");
    let (graph, foot) = inside.split_bottom(62.0);
    cylinders(ui, view, graph);
    let on = engine.lean.is_some();
    let act = Act::Send(Command::Engine(EngineCommand::LeanAssist(!on)));
    let button = Rect::centred(foot.centre(), 130.0, 50.0);
    ui.toggle(
        button,
        "Lean Assist",
        on,
        ButtonLook::default().sized(12.0),
        act,
    );
    let (tanks, electrical) = right.split_left(right.w * 0.5);
    let inside = forms::group(ui, tanks.inset(2.0), "Fuel");
    fuel::gauges(ui, view, inside);
    let inside = forms::group(ui, electrical.inset(2.0), "Electrical");
    let (a, b) = inside.split_left(inside.w * 0.5);
    let volts = [(sensors.volts, "")];
    column(
        ui.canvas,
        a,
        &limits.volts,
        ("VOLTS", 1),
        &volts,
        view.now_s,
    );
    let amps = [(sensors.amps, "")];
    column(ui.canvas, b, &limits.amps, ("AMPS", 0), &amps, view.now_s);
    let (figures, foot) = lower.split_bottom(38.0);
    others(ui, view, figures.inset(4.0));
    hours(ui, view, foot.inset(3.0));
}

/// What has no gauge of its own.
fn others(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let engine = &view.suite.engine;
    let sensors = &view.suite.sensed.engine;
    let power = engine
        .power
        .map_or_else(|| "___".to_owned(), |part| format!("{:.0}", part * 100.0));
    let trim = sensors.pitch_trim.map_or_else(
        || "___".to_owned(),
        |trim| match (trim * 100.0).round() {
            0.0 => "T.O.".to_owned(),
            part if part > 0.0 => format!("UP {part:.0}"),
            part => format!("DN {:.0}", part.abs()),
        },
    );
    let flaps = sensors
        .flaps_deg
        .map_or_else(|| "___".to_owned(), |deg| format!("{deg:.0}°"));
    let cells = [
        ("Power", power, "%"),
        ("Fuel Used", format!("{:.1}", engine.fuel_used_gal), "GAL"),
        ("Flaps", flaps, ""),
        ("Pitch Trim", trim, ""),
    ];
    for (index, (name, value, unit)) in cells.iter().enumerate() {
        let cell = area.cell([2, 2], [index % 2, index / 2], 4.0);
        line(ui.canvas, cell.inset(6.0), name, value, unit);
    }
}

/// The hours of the engine and those of the aircraft, at the foot of the page.
fn hours(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let engine = &view.suite.engine;
    ui.canvas.rounded(area, 5.0, None, Some((1.5, Theme::EDGE)));
    let y = area.centre().y;
    let style = bold(12.0, Theme::WHITE);
    let left = format!("Engine Hours {:.1}", engine.tach_h);
    ui.canvas.text(pt(area.x + 10.0, y), style.left(), &left);
    let right = format!("Total Hours {:.1}", engine.total_h);
    ui.canvas
        .text(pt(area.right() - 10.0, y), style.right(), &right);
}

/// An upright gauge with a pointer for each value, the first from the left. A value out of
/// limits flashes, and one that is not known has a cross over its side of the gauge.
fn column(
    c: &mut Canvas<'_>,
    area: Rect,
    gauge: &Gauge,
    (name, decimals): (&str, usize),
    values: &[(Option<f64>, &str)],
    now_s: f64,
) {
    let x = area.centre().x;
    c.text(pt(x, area.y + 8.0), bold(10.0, Theme::WHITE), name);
    let scale = Rect::new(x - 4.0, area.y + 50.0, 8.0, area.h - 62.0);
    let y = |v: f64| scale.bottom() - scale.h * gauge.fraction(v) as f32;
    c.fill(scale, Theme::RULE);
    for band in &gauge.bands {
        let (from, to) = (y(band.from), y(band.to));
        let part = Rect::new(scale.x, to, scale.w, from - to);
        c.fill(part, band_colour(band.kind));
    }
    let count = values.len() as f32;
    for (index, (value, letter)) in values.iter().enumerate() {
        let from_middle = (index as f32 - (count - 1.0) / 2.0) * 32.0;
        let Some(value) = *value else {
            let wide = if values.len() > 1 { 28.0 } else { 40.0 };
            let middle = pt(x + from_middle, scale.centre().y);
            cross(c, Rect::centred(middle, wide, scale.h * 0.6));
            continue;
        };
        let (colour, hidden) = judged(gauge, value, now_s);
        if !hidden {
            let text = format!("{value:.decimals$}");
            let place = pt(x + from_middle, area.y + 28.0);
            c.text(place, bold(12.0, colour).of(GroupId::Engine), &text);
        }
        let side = if index == 0 { -1.0 } else { 1.0 };
        let tip = pt(x + side * 3.0, y(value));
        let pointer = [
            tip,
            pt(tip.x + side * 14.0, tip.y - 8.0),
            pt(tip.x + side * 14.0, tip.y + 8.0),
        ];
        let body = if hidden { Theme::RED } else { Theme::WHITE };
        c.edged_polygon(&pointer, body, 1.0, Theme::BLACK);
        c.text(
            pt(tip.x + side * 9.5, tip.y),
            bold(7.5, Theme::BLACK),
            letter,
        );
    }
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let (name, popup) = if view.state.tab(Tabs::Engine) == 0 {
        ("Lean Assist", Popup::LeanAssist)
    } else {
        ("Calibrate Fuel Flow", Popup::Tool(Tool::FlowCalibration))
    };
    vec![Row::Button(name.to_owned(), Act::Instead(popup))]
}
