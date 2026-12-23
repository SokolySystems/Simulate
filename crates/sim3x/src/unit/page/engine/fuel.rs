//! The fuel computer.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::engine::EngineCommand;

use super::super::super::View;
use super::super::super::act::{Act, Entry, NumberFor};
use super::super::super::forms::{self, Tile};
use super::super::super::style::{bold, plain};
use super::column;

/// What an amount changes by at each touch, gallons.
const STEP_GAL: f64 = 1.0;
/// Fuel flow below which the distance flown on a gallon says nothing, gallons per hour.
const LEAST_FLOW_GPH: f64 = 0.5;

/// The tanks and the fuel pressure.
pub(super) fn gauges(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let sensors = &view.suite.sensed.engine;
    let limits = &view.suite.aircraft.engine;
    let tanks = [(sensors.fuel_left_gal, "L"), (sensors.fuel_right_gal, "R")];
    let (a, b) = area.split_left(area.w * 0.56);
    column(
        ui.canvas,
        a,
        &limits.fuel,
        ("QTY GAL", 0),
        &tanks,
        view.now_s,
    );
    let pressure = [(sensors.fuel_psi, "")];
    let gauge = &limits.fuel_pressure;
    column(ui.canvas, b, gauge, ("PSI", 1), &pressure, view.now_s);
}

/// The tab: the gauges, what the fuel is good for, and the amounts the pilot sets.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (left, rest) = area.split_left(area.w * 0.28);
    gauges(ui, view, Rect::new(left.x, left.y + 20.0, left.w, 300.0));
    let (figures, computer) = rest.split_left(rest.w * 0.32);
    good_for(ui, view, figures);
    calculator(ui, view, computer.inset(8.0));
}

/// How long and how far the fuel lasts, in still air, and how far a gallon does.
fn good_for(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let engine = &suite.engine;
    let sensors = &suite.sensed.engine;
    let known = |value: Option<f64>, decimals: usize| {
        value.map_or_else(|| "___".to_owned(), |v| format!("{v:.decimals$}"))
    };
    let endurance = engine.endurance_h(sensors).map_or_else(
        || "__:__".to_owned(),
        |hours| {
            let minutes = (hours * 60.0).floor() as u32;
            format!("{}:{:02}", minutes / 60, minutes % 60)
        },
    );
    let speed = suite.flight.tas_kt;
    let range = speed.and_then(|kt| engine.still_air_range_nm(sensors, kt));
    let over_ground = suite.sensed.gps.map(|fix| fix.ground_speed_kt);
    let flow = engine.flow_gph(sensors).filter(|gph| *gph > LEAST_FLOW_GPH);
    let economy = over_ground.zip(flow).map(|(kt, gph)| kt / gph);
    let facts = [
        ("Endurance", endurance, ""),
        ("No-Wind Range", known(range, 0), "nm"),
        ("Economy", known(economy, 1), "mpg"),
    ];
    for (index, (name, value, unit)) in (0_u8..).zip(facts) {
        let place = Rect::new(
            area.x + 4.0,
            area.y + 20.0 + f32::from(index) * 100.0,
            area.w - 8.0,
            84.0,
        );
        ui.canvas
            .rounded(place, 6.0, None, Some((1.5, Theme::EDGE)));
        let (upper, lower) = place.split_top(38.0);
        let title = plain(11.0, Theme::WHITE);
        ui.canvas
            .text_within(upper.centre(), title, place.w - 8.0, name);
        let style = bold(16.0, Theme::WHITE);
        let runs = [(style, value.as_str()), (style.sized(10.0), unit)];
        ui.canvas.runs(lower.centre(), Align::Centre, &runs);
    }
}

/// The amounts the pilot sets.
fn calculator(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let aircraft = &view.suite.aircraft;
    let engine = &view.suite.engine;
    let send = |command| Act::Send(Command::Engine(command));
    let row = |y: f32, tall: f32| Rect::new(area.x, area.y + y, area.w, tall);
    let remaining = engine.fuel_remaining();
    let shown = remaining.map_or_else(|| "___".to_owned(), |gal| format!("{gal:.1}"));
    amount(
        ui,
        row(12.0, 62.0),
        ("Fuel Remaining", &shown),
        [-STEP_GAL, STEP_GAL].map(|by| {
            let changed = remaining.unwrap_or(0.0) + by;
            send(EngineCommand::FuelRemaining(changed))
        }),
        NumberFor::FuelRemaining,
        remaining.is_some_and(|gal| gal > 0.0),
    );
    let presets = vec![
        Tile::new(
            &format!("{:.0} gal", aircraft.fuel_capacity_gal),
            send(EngineCommand::FuelFull),
        ),
        Tile::new(
            &format!("{:.0} gal", aircraft.fuel_tabs_gal),
            send(EngineCommand::FuelTabs),
        ),
    ];
    let middle = row(82.0, 50.0);
    let middle = Rect::new(middle.x + middle.w * 0.15, middle.y, middle.w * 0.7, 50.0);
    forms::grid(ui, middle, 2, 50.0, presets);
    let rule = area.y + 154.0;
    let ends = [pt(area.x + 12.0, rule), pt(area.right() - 12.0, rule)];
    ui.canvas.path(&ends, 1.5, Theme::RULE);
    let used = engine.fuel_used_gal;
    amount(
        ui,
        row(176.0, 62.0),
        ("Fuel Used", &format!("{used:.1}")),
        [-STEP_GAL, STEP_GAL].map(|by| send(EngineCommand::FuelUsed((used + by).max(0.0)))),
        NumberFor::FuelUsed,
        used > 0.0,
    );
    let look = ButtonLook::default().sized(13.0);
    let reset = Rect::centred(pt(area.centre().x, area.y + 272.0), 130.0, 50.0);
    ui.button(reset, "Reset", look, send(EngineCommand::ResetUsed));
}

/// An amount that is typed when it is pressed, between a button that takes some away and one
/// that adds some.
fn amount(
    ui: &mut Ui<'_, '_, Act>,
    place: Rect,
    (name, gallons): (&str, &str),
    [less, more]: [Act; 2],
    typed: NumberFor,
    some: bool,
) {
    let look = ButtonLook::default().sized(15.0);
    let (minus, rest) = place.split_left(50.0);
    let (middle, plus) = rest.split_left(rest.w - 50.0);
    ui.button(minus, "-", look.enabled(some), less);
    ui.button(plus, "+", look, more);
    let middle = Rect::new(middle.x + 2.0, middle.y, middle.w - 4.0, middle.h);
    let shown = format!("{gallons} gal");
    let act = Act::Enter(Entry::Number(typed));
    ui.setting(middle, name, &shown, look.sized(13.0), act);
}
