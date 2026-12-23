//! How a keypad looks.

use std::cmp::Ordering;

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, Select};
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit};

use super::super::View;
use super::super::act::{Act, Entry, KeyCap, NumberFor, Pad, PointFor, Popup, TextFor};
use super::super::style::{bold, compass, plain};
use super::super::symbols::{self, Ground};
use super::{Keys, place, radio};

/// Gap between keys.
const GAP: f32 = 6.0;

/// Size of the window a keypad needs.
pub(crate) fn size(pad: &Pad) -> [f32; 2] {
    match pad.entry.keys() {
        Keys::Letters => [548.0, 560.0],
        Keys::Digits { .. } if radio::has_window(&pad.entry) => radio::size(&pad.entry),
        Keys::Digits { .. } if matches!(pad.entry, Entry::Place(_)) => [430.0, 600.0],
        Keys::Digits { .. } => [380.0, 510.0],
    }
}

fn title(entry: &Entry) -> &'static str {
    match entry {
        Entry::Heading => "Selected Heading",
        Entry::Altitude => "Selected Altitude",
        Entry::Baro => "Baro Setting",
        Entry::Course => "Selected Course",
        Entry::Obs => "OBS Course",
        Entry::Minimums => "Minimums",
        Entry::Code => "Transponder",
        Entry::Frequency(_) | Entry::OwnFrequency(..) => "Frequency",
        Entry::Point(PointFor::Procedures(_)) => "Airport Identifier",
        Entry::Point(_) => "Waypoint Identifier",
        Entry::Place(_) => "Location",
        Entry::UserAltitude(_) => "Waypoint Altitude",
        Entry::Text(text) => match text {
            TextFor::FlightId => "Flight ID",
            TextFor::FrequencyName(_) => "Name",
            TextFor::PlanName => "Flight Plan Name",
            TextFor::UserName(_) => "Waypoint Name",
            TextFor::TrackName(_) => "Track Name",
            TextFor::SearchName(_) => "Search Name",
            TextFor::SearchCity(_) => "Search City",
            TextFor::Airway(_) => "Airway",
        },
        Entry::Number(number) => match number {
            NumberFor::FuelRemaining => "Fuel Remaining",
            NumberFor::FuelUsed => "Fuel Used",
            NumberFor::ActualFuel => "Actual Fuel Used",
            NumberFor::Station(_) => "Weight",
            NumberFor::LoadedFuel => "Fuel",
            NumberFor::ProximityRadius(_) => "Radius",
            NumberFor::TrackEvery | NumberFor::VectorLength => "Distance",
            NumberFor::LimitAt(_) | NumberFor::VnavAltitude => "Altitude",
            NumberFor::VnavRate => "Descent Rate",
            NumberFor::VnavBefore => "Distance",
            NumberFor::ArrivalAlarm
            | NumberFor::WaypointDistance
            | NumberFor::TransitionDistance => "Distance",
            NumberFor::TankInterval => "Interval",
            NumberFor::TankFuel => "Fuel Used Interval",
            NumberFor::FlowAdjustment => "Fuel Flow Adjustment",
            NumberFor::DirectCourse => "Course",
            NumberFor::PlanFuel => "Plan Fuel",
            NumberFor::PlanSpeed => "Plan Speed",
            NumberFor::RunwayLength => "Min Runway Length",
        },
    }
}

fn unit(entry: &Entry, suite: &Suite) -> &'static str {
    let units = &suite.settings.units;
    match entry {
        Entry::Heading | Entry::Course | Entry::Obs | Entry::Number(NumberFor::DirectCourse) => "°",
        Entry::Altitude | Entry::Minimums | Entry::UserAltitude(_) => "FT",
        Entry::Baro => units.pressure.letters(),
        Entry::Number(number) => match number {
            NumberFor::Station(_) if units.kilograms => "KG",
            NumberFor::Station(_) => "LB",
            NumberFor::LimitAt(_) | NumberFor::VnavAltitude | NumberFor::RunwayLength => "FT",
            NumberFor::VnavRate => "FPM",
            NumberFor::VnavBefore
            | NumberFor::ArrivalAlarm
            | NumberFor::WaypointDistance
            | NumberFor::TransitionDistance
            | NumberFor::ProximityRadius(_)
            | NumberFor::TrackEvery
            | NumberFor::VectorLength => "NM",
            NumberFor::LoadedFuel => "GAL",
            NumberFor::TankInterval => "MIN",
            NumberFor::FlowAdjustment => "%",
            NumberFor::PlanFuel => "GAL/HR",
            NumberFor::PlanSpeed => "KT",
            _ => "GAL",
        },
        _ => "",
    }
}

/// What has been typed, before the cursor, under it and after it, with the point where the
/// value has one.
fn written(pad: &Pad, suite: &Suite) -> [String; 3] {
    let point = match pad.entry {
        Entry::Frequency(_) | Entry::OwnFrequency(..) => Some(3),
        Entry::Baro if !suite.settings.units.pressure.is_metric() => Some(2),
        _ => None,
    };
    let mut parts = [const { String::new() }; 3];
    let [before, under, after] = &mut parts;
    for (at, letter) in pad.typed.chars().enumerate() {
        if point == Some(at) {
            let part = if at > pad.cursor {
                &mut *after
            } else {
                &mut *before
            };
            part.push('.');
        }
        let part = match at.cmp(&pad.cursor) {
            Ordering::Less => &mut *before,
            Ordering::Equal => &mut *under,
            Ordering::Greater => &mut *after,
        };
        part.push(letter);
    }
    parts
}

/// Draws the keypad inside `window`.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, window: Rect) {
    let suite = view.suite;
    let inside = ui.window(window, title(&pad.entry), Some(Act::Nothing));
    let (top, rest) = inside.split_top(74.0);
    let (keys, bottom) = rest.split_bottom(58.0);
    let letters = pad.entry.keys() == Keys::Letters;
    field(ui, view, pad, top);
    if letters {
        letter_keys(ui, suite, keys);
    } else {
        if matches!(pad.entry, Entry::Place(_)) {
            let (figures, controls) = keys.split_bottom(62.0);
            digit_keys(ui, pad, figures);
            place::arrows(ui, controls.inset(3.0));
        } else {
            digit_keys(ui, pad, keys);
        }
    }
    let look = ButtonLook::default();
    let cancel = Rect::new(bottom.x, bottom.y + 6.0, 96.0, 50.0);
    ui.button(cancel, "Cancel", look, Act::Close);
    let enter = Rect::new(bottom.right() - 96.0, bottom.y + 6.0, 96.0, 50.0);
    ui.button(enter, "Enter", look.focused(true), Act::Key(KeyCap::Enter));
    let between = Rect::new(
        cancel.right() + GAP,
        cancel.y,
        enter.x - cancel.right() - 2.0 * GAP,
        50.0,
    );
    shortcuts(ui, suite, pad, between);
}

/// The value being typed, the backspace key, and the point an identifier means.
fn field(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, area: Rect) {
    let look = ButtonLook::default().sized(11.0);
    let back = Rect::new(area.right() - 82.0, area.y + 2.0, 82.0, 62.0);
    ui.button(back, "Backspace", look, Act::Key(KeyCap::Backspace));
    let mut left = area.x;
    if let Entry::Point(what) = &pad.entry {
        let find = Rect::new(area.x, area.y + 2.0, 72.0, 62.0);
        ui.button(find, "Find", look, Act::Open(Popup::Find(*what)));
        left = find.right() + GAP;
    }
    if matches!(pad.entry, Entry::Place(_)) {
        let lines = Rect::new(left, area.y + 2.0, back.x - left - GAP, 62.0);
        place::field(ui, pad, lines);
        return;
    }
    let line = Rect::new(left, area.y + 2.0, back.x - left - GAP, 36.0);
    ui.canvas.fill(line, sim_glass::Rgba8::rgb(64, 68, 72));
    ui.canvas.frame(line, 1.5, Theme::EDGE);
    let [before, under, after] = written(pad, view.suite);
    let unit = unit(&pad.entry, view.suite);
    let style = bold(19.0, Theme::CYAN).left();
    let y = line.centre().y;
    // The points the identifier may mean, the likeliest first.
    let predicted = view
        .cache
        .matches
        .first()
        .filter(|_| matches!(pad.entry, Entry::Point(_)) && !pad.typed.is_empty());
    let left = line.x + 9.0;
    let wide = |ui: &mut Ui<'_, '_, Act>, text: &str| ui.canvas.width(style, text);
    let cursor_x = left + wide(ui, &before);
    // The next character replaces what is marked: all of the present value at first.
    let marked = if pad.fresh {
        [left, wide(ui, &format!("{before}{under}{after}"))]
    } else {
        [cursor_x, wide(ui, &under)]
    };
    let [from, width] = marked;
    if width > 0.0 {
        let behind = Rect::new(from - 1.5, line.y + 4.0, width + 3.0, line.h - 8.0);
        ui.canvas.fill(behind, sim_glass::Rgba8::rgb(0, 86, 104));
    }
    // What the database completes is lettered dimmer than what was typed.
    let rest = predicted
        .and_then(|point| point.ident.strip_prefix(pad.typed.as_str()))
        .unwrap_or("");
    ui.canvas.runs(
        pt(left, y),
        Align::Left,
        &[
            (style, before.as_str()),
            (style, under.as_str()),
            (style, after.as_str()),
            (style.coloured(Theme::with_alpha(Theme::CYAN, 130)), rest),
            (style.sized(11.0), unit),
        ],
    );
    let caret = Rect::new(cursor_x + 2.0, line.y + 6.0, 2.5, line.h - 12.0);
    if !pad.fresh && under.is_empty() {
        ui.canvas.fill(caret, Theme::WHITE);
    }
    if let Some(point) = predicted {
        let place = (pt(line.right() - 18.0, y), 9.0);
        symbols::known(ui.canvas, view.db, place, point, Ground::Coloured);
        let name = format!("{}  {}", point.name, point.region);
        ui.canvas.text_within(
            pt(line.x + 4.0, line.bottom() + 15.0),
            plain(12.0, Theme::WHITE).left(),
            line.w - 8.0,
            &name,
        );
    } else if matches!(pad.entry, Entry::Point(_)) && !pad.typed.is_empty() {
        ui.canvas.text(
            pt(line.x + 4.0, line.bottom() + 15.0),
            plain(12.0, Theme::LABEL).left(),
            "No matches found",
        );
    }
}

fn letter_keys(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let rows: [&str; 4] = if suite.settings.display.alphabetical_keys {
        ["1234567890", "ABCDEFGHIJ", "KLMNOPQRS", "TUVWXYZ "]
    } else {
        ["1234567890", "QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM "]
    };
    let wide = (area.w - 9.0 * GAP) / 10.0;
    let tall = ((area.h - 3.0 * GAP) / 4.0).min(74.0);
    for (row, letters) in (0_u8..).zip(rows) {
        let y = area.y + 4.0 + f32::from(row) * (tall + GAP);
        let count = letters.len() as f32;
        let last_wide = letters.ends_with(' ');
        let width = count * (wide + GAP) - GAP + if last_wide { wide } else { 0.0 };
        let mut x = area.x + (area.w - width) / 2.0;
        for letter in letters.chars() {
            let space = letter == ' ';
            let w = if space { 2.0 * wide } else { wide };
            let key = Rect::new(x, y, w, tall);
            let label = if space {
                "Space".to_owned()
            } else {
                letter.to_string()
            };
            let look = ButtonLook::default().sized(if space { 11.0 } else { 18.0 });
            ui.button(key, &label, look, Act::Key(KeyCap::Type(letter)));
            x += w + GAP;
        }
    }
}

/// A round key, as the figures of a keypad are.
pub(super) fn round_key(ui: &mut Ui<'_, '_, Act>, cell: Rect, label: &str, act: Option<Act>) {
    let centre = cell.centre();
    let radius = cell.h.min(cell.w) / 2.0;
    let place = Rect::centred(centre, radius * 2.0, radius * 2.0);
    let lit = act.is_some() && ui.is_pressed(place);
    let (body, edge) = if lit {
        (Theme::LIT_BOTTOM, Theme::CYAN)
    } else {
        (Theme::BUTTON_BOTTOM, Theme::EDGE)
    };
    ui.canvas.disc(centre, radius, body);
    ui.canvas.disc(
        pt(centre.x, centre.y - radius * 0.12),
        radius * 0.82,
        if lit {
            Theme::LIT_TOP
        } else {
            sim_glass::Rgba8::rgb(44, 49, 54)
        },
    );
    ui.canvas.ring(centre, radius, 1.5, edge);
    let letters = if act.is_some() {
        Theme::WHITE
    } else {
        Theme::DISABLED
    };
    ui.canvas.text(centre, bold(19.0, letters), label);
    if let Some(act) = act {
        ui.hit(place, act);
    }
}

fn digit_keys(ui: &mut Ui<'_, '_, Act>, pad: &Pad, area: Rect) {
    let digit = |digit: char| Some(Act::Key(KeyCap::Type(digit)));
    for index in 0..9_u8 {
        let place = [usize::from(index % 3), usize::from(index / 3)];
        let figure = char::from(b'1' + index);
        let cell = area.cell([3, 4], place, GAP);
        round_key(ui, cell, &figure.to_string(), digit(figure));
    }
    round_key(ui, area.cell([3, 4], [1, 3], GAP), "0", digit('0'));
    if matches!(pad.entry, Entry::Place(_)) {
        for (column, name, longitude) in [(0, "N/S", false), (2, "E/W", true)] {
            let cell = area.cell([3, 4], [column, 3], GAP);
            round_key(ui, cell, name, digit(pad.side(longitude)));
        }
        return;
    }
    let Keys::Digits { point, sign } = pad.entry.keys() else {
        return;
    };
    if point {
        round_key(ui, area.cell([3, 4], [2, 3], GAP), ".", digit('.'));
    }
    if sign {
        let act = Some(Act::Key(KeyCap::Sign));
        round_key(ui, area.cell([3, 4], [0, 3], GAP), "±", act);
    }
}

/// A button that writes `value` on the keypad, when there is one.
fn filled(label: &str, value: Option<String>) -> (&str, Act, bool) {
    let known = value.is_some();
    (label, value.map_or(Act::Nothing, Act::Fill), known)
}

fn current(value: Option<String>) -> (&'static str, Act, bool) {
    filled("Set To\nCurrent", value)
}

/// What the present values offer beside typing.
fn shortcuts(ui: &mut Ui<'_, '_, Act>, suite: &Suite, pad: &Pad, area: Rect) {
    let select = |select| Act::SendClose(Command::Select(select));
    let grounded = suite.sensed.on_ground;
    let mut offered: Vec<(&str, Act, bool)> = match &pad.entry {
        Entry::Heading => {
            let attitude = suite.sensed.attitude;
            let heading = attitude.and_then(|attitude| attitude.heading_deg);
            vec![current(heading.map(compass))]
        }
        Entry::Altitude => {
            let altitude = suite.flight.altitude_ft;
            vec![current(
                altitude.map(|ft| format!("{:.0}", (ft / 10.0).round() * 10.0)),
            )]
        }
        Entry::Obs => {
            let to_waypoint = suite.fms.guidance.map(|guidance| {
                compass(wrap_360(guidance.bearing_deg - suite.flight.variation_deg))
            });
            let release = Act::SendClose(Command::Plan(PlanCommand::Obs(None)));
            let mut offered = vec![filled("Sync\nCourse", to_waypoint)];
            if suite.fms.obs_deg.is_some() {
                offered.push(("Release\nOBS Hold", release, true));
            }
            offered
        }
        Entry::Baro => vec![
            ("Set For\nField", select(Select::BaroForField), grounded),
            (
                "Set To\nStandard",
                select(Select::Baro(
                    sim3x_avionics::suite::selections::STANDARD_INHG,
                )),
                true,
            ),
        ],
        Entry::Course => vec![("Center\nCDI", select(Select::CentreCourse), true)],
        Entry::Minimums => vec![("Off", select(Select::Minimums(None)), true)],
        Entry::Number(NumberFor::LimitAt(index)) => vec![(
            "Remove",
            Act::All(vec![Act::Edit(PlanEdit::Limit(*index, None)), Act::Close]),
            true,
        )],
        _ => Vec::new(),
    };
    let count = offered.len();
    if count == 0 {
        return;
    }
    for (index, (label, act, enabled)) in offered.drain(..).enumerate() {
        let cell = area.cell([count, 1], [index, 0], GAP);
        let look = ButtonLook::default().sized(11.0).enabled(enabled);
        ui.button(cell, label, look, act);
    }
}
