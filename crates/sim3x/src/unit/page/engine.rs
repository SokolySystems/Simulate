//! The engine page: every gauge the strip has no room for, and the fuel computer.

use sim_glass::{Align, ButtonLook, Canvas, GroupId, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::aircraft::Gauge;
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::engine::{EngineCommand, LeanAssist};

use super::super::View;
use super::super::act::{Act, Entry, NumberFor, Popup, Tabs};
use super::super::eis::{band_colour, line};
use super::super::fields::enroute;
use super::super::forms::{self, Row, Tile};
use super::super::style::{bold, plain};

/// A cylinder that has peaked.
const PEAKED: Rgba8 = Rgba8::rgb(64, 196, 208);
/// What the fuel remaining changes by at each touch, gallons.
const FUEL_STEP_GAL: f64 = 1.0;

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let names = ["Main", "Fuel Calculator"];
    let body = forms::tabs(ui, view.state, area.inset(4.0), Tabs::Engine, &names);
    if view.state.tab(Tabs::Engine) == 0 {
        main(ui, view, body);
    } else {
        fuel(ui, view, body);
    }
}

/// A frame with its title set into the top edge.
fn group(ui: &mut Ui<'_, '_, Act>, area: Rect, title: &str) -> Rect {
    let r = Rect::new(area.x, area.y + 8.0, area.w, area.h - 8.0);
    ui.canvas.rounded(r, 6.0, None, Some((1.5, Theme::EDGE)));
    let style = bold(11.0, Theme::WHITE);
    let wide = ui.canvas.width(style, title) + 14.0;
    let at = pt(r.centre().x, r.y);
    ui.canvas.fill(Rect::centred(at, wide, 14.0), Theme::PANEL);
    ui.canvas.text(at, style, title);
    r.inset(8.0)
}

fn main(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let engine = &view.suite.engine;
    let sensors = &view.suite.sensed.engine;
    let limits = &view.suite.aircraft.engine;
    let (upper, lower) = area.split_top(area.h - 118.0);
    let (left, right) = upper.split_left(upper.w * 0.54);
    let inside = group(ui, left.inset(2.0), "Temperature");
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
    let (fuel, electrical) = right.split_left(right.w * 0.5);
    let inside = group(ui, fuel.inset(2.0), "Fuel");
    let tanks = [(sensors.fuel_left_gal, "L"), (sensors.fuel_right_gal, "R")];
    let (a, b) = inside.split_left(inside.w * 0.56);
    column(ui.canvas, a, &limits.fuel, ("QTY GAL", 0), &tanks);
    let pressure = [(sensors.fuel_psi, "")];
    column(ui.canvas, b, &limits.fuel_pressure, ("PSI", 1), &pressure);
    let inside = group(ui, electrical.inset(2.0), "Electrical");
    let (a, b) = inside.split_left(inside.w * 0.5);
    column(
        ui.canvas,
        a,
        &limits.volts,
        ("VOLTS", 1),
        &[(sensors.volts, "")],
    );
    column(
        ui.canvas,
        b,
        &limits.amps,
        ("AMPS", 0),
        &[(sensors.amps, "")],
    );
    hours(ui, view, lower.inset(6.0));
}

fn hours(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let engine = &view.suite.engine;
    let sensors = &view.suite.sensed.engine;
    let one = |value: f64| format!("{value:.1}");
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
        ("Fuel Used", one(engine.fuel_used_gal), "GAL"),
        ("Flaps", flaps, ""),
        ("Pitch Trim", trim, ""),
        ("Engine Hours", one(engine.tach_h), "HRS"),
        ("Total Hours", one(engine.total_h), "HRS"),
    ];
    for (index, (name, value, unit)) in cells.iter().enumerate() {
        let cell = area.cell([2, 3], [index % 2, index / 2], 4.0);
        line(ui.canvas, cell.inset(6.0), name, value, unit);
    }
}

/// An upright gauge with a pointer for each value, the first from the left.
fn column(
    c: &mut Canvas<'_>,
    area: Rect,
    gauge: &Gauge,
    (name, decimals): (&str, usize),
    values: &[(Option<f64>, &str)],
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
        let place = pt(
            x + (index as f32 - (count - 1.0) / 2.0) * 32.0,
            area.y + 28.0,
        );
        let Some(value) = *value else {
            c.text(place, bold(13.0, Theme::RED), "X");
            continue;
        };
        let colour = match gauge.judge(value) {
            sim3x_avionics::aircraft::BandKind::Warning => Theme::RED,
            sim3x_avionics::aircraft::BandKind::Caution => Theme::YELLOW,
            _ => Theme::WHITE,
        };
        let text = format!("{value:.decimals$}");
        c.text(place, bold(12.0, colour).of(GroupId::Engine), &text);
        let side = if index == 0 { -1.0 } else { 1.0 };
        let tip = pt(x + side * 3.0, y(value));
        let pointer = [
            tip,
            pt(tip.x + side * 14.0, tip.y - 8.0),
            pt(tip.x + side * 14.0, tip.y + 8.0),
        ];
        c.edged_polygon(&pointer, Theme::WHITE, 1.0, Theme::BLACK);
        c.text(
            pt(tip.x + side * 9.5, tip.y),
            bold(7.5, Theme::BLACK),
            letter,
        );
    }
}

/// The exhaust temperatures as columns with a line for each head's, and with lean assist
/// on, how far each is from its peak.
pub(crate) fn cylinders(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let limits = &view.suite.aircraft.engine;
    let sensors = &view.suite.sensed.engine;
    let lean = view.suite.engine.lean;
    let label = bold(10.5, Theme::WHITE);
    let plot = Rect::new(area.x + 40.0, area.y + 34.0, area.w - 78.0, area.h - 66.0);
    ui.canvas
        .text(pt(area.x + 2.0, area.y + 10.0), label.left(), "CHT");
    ui.canvas
        .text(pt(area.right() - 2.0, area.y + 10.0), label.right(), "°F");
    let cht_y = |v: f64| plot.bottom() - plot.h * limits.cht.fraction(v) as f32;
    let egt_y = |v: f64| plot.bottom() - plot.h * limits.egt.fraction(v) as f32;
    for band in &limits.cht.bands {
        let (from, to) = (cht_y(band.from), cht_y(band.to));
        let part = Rect::new(plot.x - 14.0, to, 7.0, from - to);
        ui.canvas.fill(part, band_colour(band.kind));
        if band.kind == sim3x_avionics::aircraft::BandKind::Warning {
            let y = cht_y(band.from);
            ui.canvas
                .line(pt(plot.x, y), pt(plot.right(), y), 1.5, Theme::RED);
        }
    }
    let foot = plot.bottom() + 16.0;
    let (name, colour) = if lean.is_some() {
        ("LEAN", PEAKED)
    } else {
        ("EGT", Theme::WHITE)
    };
    ui.canvas
        .text(pt(area.x + 2.0, foot), label.left().coloured(colour), name);
    let readings = sensors.egt_f.iter().zip(&sensors.cht_f).enumerate();
    let step = plot.w / sensors.egt_f.len() as f32;
    for (index, (egt, cht)) in readings {
        let x = plot.x + step * (index as f32 + 0.5);
        let peak = lean.and_then(|lean| lean.cylinders.get(index).and_then(|c| c.peak_f));
        if let Some(egt) = *egt {
            let top = egt_y(egt);
            let body = Rect::new(x - step * 0.34, top, step * 0.68, plot.bottom() - top);
            let colour = if peak.is_some() {
                PEAKED
            } else {
                Rgba8::rgb(38, 170, 52)
            };
            ui.canvas.fill(body, colour);
        }
        if let Some(peak) = peak {
            let top = egt_y(peak);
            let body = Rect::new(x - step * 0.34, top, step * 0.68, plot.bottom() - top);
            ui.canvas.frame(body, 1.2, PEAKED);
            let at = pt(x, top - 8.0);
            let style = bold(9.5, Theme::LABEL);
            ui.canvas.text(at, style, &format!("{peak:.0}"));
        }
        if let Some(cht) = *cht {
            let y = cht_y(cht);
            let ends = [pt(x - step * 0.42, y), pt(x + step * 0.42, y)];
            ui.canvas.path(&ends, 4.0, Theme::WHITE);
        }
        let style = bold(10.5, Theme::WHITE).of(GroupId::Engine);
        let text = cht.map_or_else(|| "X".to_owned(), |v| format!("{v:.0}"));
        ui.canvas.text(pt(x, area.y + 10.0), style, &text);
        let number = (index + 1).to_string();
        let at = pt(x, plot.bottom() - 9.0);
        ui.canvas.text(at, bold(9.5, Theme::BLACK), &number);
        exhaust(ui, (x, foot, step), index, *egt, lean);
    }
    ui.canvas.path(
        &[
            pt(plot.x, plot.y),
            pt(plot.x, plot.bottom()),
            pt(plot.right(), plot.bottom()),
        ],
        1.2,
        Theme::RULE,
    );
}

/// The exhaust temperature beneath a column, or how far it is from its peak: the first to
/// peak stands in a solid box and the last in a hollow one.
fn exhaust(
    ui: &mut Ui<'_, '_, Act>,
    (x, y, step): (f32, f32, f32),
    index: usize,
    egt: Option<f64>,
    lean: Option<LeanAssist>,
) {
    let at = pt(x, y);
    let style = bold(10.5, Theme::WHITE).of(GroupId::Engine);
    let Some(egt) = egt else {
        ui.canvas.text(at, bold(10.5, Theme::RED), "X");
        return;
    };
    let peak = lean.and_then(|lean| lean.cylinders.get(index).and_then(|c| c.peak_f));
    let (Some(lean), Some(peak)) = (lean, peak) else {
        ui.canvas.text(at, style, &format!("{egt:.0}"));
        return;
    };
    let is = |which: Option<u8>| which.is_some_and(|which| usize::from(which) == index);
    let plate = Rect::centred(at, step * 0.76, 17.0);
    let text = format!("{:.0}", egt - peak);
    if is(lean.first) {
        ui.canvas.fill(plate, PEAKED);
        ui.canvas.text(at, style.coloured(Theme::BLACK), &text);
        return;
    }
    if is(lean.last) {
        ui.canvas.frame(plate, 1.5, PEAKED);
    }
    ui.canvas.text(at, style.coloured(PEAKED), &text);
}

fn fuel(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let engine = &suite.engine;
    let sensors = &suite.sensed.engine;
    let limits = &suite.aircraft.engine;
    let (gauges, rest) = area.split_left(area.w * 0.28);
    let tanks = [(sensors.fuel_left_gal, "L"), (sensors.fuel_right_gal, "R")];
    let gauges = Rect::new(gauges.x, gauges.y + 20.0, gauges.w, 300.0);
    let (a, b) = gauges.split_left(gauges.w * 0.56);
    column(ui.canvas, a, &limits.fuel, ("QTY GAL", 0), &tanks);
    let pressure = [(sensors.fuel_psi, "")];
    column(ui.canvas, b, &limits.fuel_pressure, ("PSI", 1), &pressure);
    let (figures, computer) = rest.split_left(rest.w * 0.36);
    let speed = suite.sensed.gps.map(|fix| fix.ground_speed_kt);
    let hours = engine.endurance_h(sensors);
    let flow = engine.flow_gph(sensors).filter(|flow| *flow > 0.5);
    let known = |value: Option<f64>, decimals: usize, unit: &str| {
        value.map_or_else(
            || format!("___ {unit}"),
            |v| format!("{v:.decimals$} {unit}"),
        )
    };
    let endurance = hours.map_or_else(|| "__:__".to_owned(), |h| enroute(h * 3_600.0));
    let range = hours.zip(speed).map(|(h, kt)| h * kt);
    let economy = speed.zip(flow).map(|(kt, gph)| kt / gph);
    let facts = [
        ("Endurance", endurance),
        ("No-Wind Range", known(range, 0, "NM")),
        ("Economy", known(economy, 1, "NM/G")),
    ];
    for (index, (name, value)) in (0_u8..).zip(facts) {
        let place = Rect::new(
            figures.x + 6.0,
            figures.y + 20.0 + f32::from(index) * 100.0,
            figures.w - 12.0,
            84.0,
        );
        ui.canvas
            .rounded(place, 6.0, None, Some((1.5, Theme::EDGE)));
        let (upper, lower) = place.split_top(38.0);
        ui.canvas
            .text(upper.centre(), plain(11.5, Theme::LABEL), name);
        ui.canvas
            .text(lower.centre(), bold(16.0, Theme::WHITE), &value);
    }
    calculator(ui, view, computer.inset(8.0));
}

/// The amounts the pilot sets.
fn calculator(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let aircraft = &view.suite.aircraft;
    let engine = &view.suite.engine;
    let look = ButtonLook::default().sized(13.0);
    let send = |command| Act::Send(Command::Engine(command));
    let gallons = |gal: f64| format!("{gal:.1} GAL");
    let row = |index: u8| {
        let y = area.y + 12.0 + f32::from(index) * 66.0;
        Rect::new(area.x, y, area.w, 56.0)
    };
    let amount = |ui: &mut Ui<'_, '_, Act>, place: Rect, name: &str, now: f64, what: NumberFor| {
        ui.setting(
            place,
            name,
            &gallons(now),
            look,
            Act::Enter(Entry::Number(what)),
        );
    };
    let remaining = engine.fuel_remaining_gal;
    let place = row(0);
    let (minus, rest) = place.split_left(44.0);
    let (middle, plus) = rest.split_left(rest.w - 44.0);
    let less = send(EngineCommand::FuelRemaining(remaining - FUEL_STEP_GAL));
    ui.button(minus, "-", look, less);
    let what = NumberFor::FuelRemaining;
    amount(ui, middle.inset(1.0), "Fuel Remaining", remaining, what);
    let more = send(EngineCommand::FuelRemaining(remaining + FUEL_STEP_GAL));
    ui.button(plus, "+", look, more);
    let presets = vec![
        Tile::new(
            &format!("Full\n{:.0} GAL", aircraft.fuel_capacity_gal),
            send(EngineCommand::FuelFull),
        ),
        Tile::new(
            &format!("Tabs\n{:.0} GAL", aircraft.fuel_tabs_gal),
            send(EngineCommand::FuelTabs),
        ),
    ];
    forms::grid(ui, row(1), 2, 56.0, presets);
    let (used, reset) = row(3).split_left(area.w * 0.62);
    let what = NumberFor::FuelUsed;
    amount(ui, used.inset(1.0), "Fuel Used", engine.fuel_used_gal, what);
    ui.button(
        reset.inset(1.0),
        "Reset",
        look,
        send(EngineCommand::ResetUsed),
    );
    let correction = (engine.flow_factor - 1.0) * 100.0;
    ui.canvas.runs(
        pt(area.centre().x, area.y + 300.0),
        Align::Centre,
        &[
            (plain(11.5, Theme::LABEL), "Fuel flow adjustment  "),
            (bold(12.0, Theme::WHITE), &format!("{correction:+.1}%")),
        ],
    );
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    if view.state.tab(Tabs::Engine) == 0 {
        return vec![Row::Button(
            "Lean Assist...".to_owned(),
            Act::Instead(Popup::LeanAssist),
        )];
    }
    let engine = &view.suite.engine;
    vec![
        Row::Heading("Calibrate Fuel Flow"),
        Row::Fact(
            "Estimated Fuel Used".to_owned(),
            format!("{:.1} GAL", engine.fuel_used_gal),
        ),
        Row::typed(
            "Actual Fuel Used",
            format!("{:.1} GAL", engine.fuel_used_gal),
            Entry::Number(NumberFor::ActualFuel),
        ),
        Row::Fact(
            "Adjustment".to_owned(),
            format!("{:+.1}%", (engine.flow_factor - 1.0) * 100.0),
        ),
    ]
}
