//! How a keypad looks.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand, Select, TunerId};
use sim3x_avionics::navdata::NavPoint;
use sim3x_avionics::suite::radios::TransponderMode;

use super::super::act::{Act, Entry, KeyCap, NumberFor, Pad, Popup, TextFor};
use super::super::style::{bold, plain};
use super::super::symbols;
use super::Keys;

/// Gap between keys.
const GAP: f32 = 6.0;

/// Size of the window a keypad needs.
pub(crate) fn size(pad: &Pad) -> [f32; 2] {
    match pad.entry.keys() {
        Keys::Letters => [548.0, 560.0],
        Keys::Digits { .. } => match pad.entry {
            Entry::Code => [430.0, 440.0],
            Entry::Frequency(_) => [430.0, 600.0],
            _ => [380.0, 510.0],
        },
    }
}

fn title(entry: &Entry) -> &'static str {
    match entry {
        Entry::Heading => "Selected Heading",
        Entry::Altitude => "Selected Altitude",
        Entry::Baro => "Baro Setting",
        Entry::Course => "Selected Course",
        Entry::Minimums => "Minimums",
        Entry::Code => "Transponder Code",
        Entry::Frequency(TunerId::Com(_)) => "COM Standby Frequency",
        Entry::Frequency(TunerId::Nav(_)) => "NAV Standby Frequency",
        Entry::Point(_) => "Waypoint Identifier",
        Entry::Text(text) => match text {
            TextFor::FlightId => "Flight ID",
            TextFor::PlanName(_) => "Flight Plan Name",
            TextFor::UserName(_) => "Waypoint Name",
            TextFor::SearchName => "Search Name",
            TextFor::SearchCity => "Search City",
            TextFor::Airway(_) => "Airway",
        },
        Entry::Number(number) => match number {
            NumberFor::FuelRemaining => "Fuel Remaining",
            NumberFor::FuelUsed => "Fuel Used",
            NumberFor::ActualFuel => "Actual Fuel Used",
            NumberFor::Station(_) => "Weight",
            NumberFor::Burn => "Estimated Fuel Burn",
            NumberFor::LimitAt(_) | NumberFor::VnavAltitude => "Altitude",
            NumberFor::VnavRate => "Descent Rate",
            NumberFor::VnavBefore => "Distance Before",
            NumberFor::ArrivalAlarm
            | NumberFor::WaypointDistance
            | NumberFor::TransitionDistance => "Distance",
            NumberFor::TankInterval => "Interval",
            NumberFor::DirectCourse => "Course",
        },
    }
}

fn unit(entry: &Entry, suite: &Suite) -> &'static str {
    let units = &suite.settings.units;
    match entry {
        Entry::Heading | Entry::Course | Entry::Number(NumberFor::DirectCourse) => "°",
        Entry::Altitude | Entry::Minimums => "FT",
        Entry::Baro if units.hectopascals => "HPA",
        Entry::Baro => "IN",
        Entry::Number(number) => match number {
            NumberFor::Station(_) if units.kilograms => "KG",
            NumberFor::Station(_) => "LB",
            NumberFor::LimitAt(_) | NumberFor::VnavAltitude => "FT",
            NumberFor::VnavRate => "FPM",
            NumberFor::VnavBefore
            | NumberFor::ArrivalAlarm
            | NumberFor::WaypointDistance
            | NumberFor::TransitionDistance => "NM",
            NumberFor::TankInterval => "MIN",
            _ => "GAL",
        },
        _ => "",
    }
}

/// What has been typed, with the point where the value has one.
fn written(pad: &Pad, suite: &Suite) -> String {
    let typed = pad.typed.as_str();
    let split = match pad.entry {
        Entry::Frequency(_) => 3,
        Entry::Baro if !suite.settings.units.hectopascals => 2,
        _ => return typed.to_owned(),
    };
    match (typed.get(..split), typed.get(split..)) {
        (Some(whole), Some(rest)) if !rest.is_empty() => format!("{whole}.{rest}"),
        _ => typed.to_owned(),
    }
}

/// Draws the keypad inside `window`. `found` are the points an identifier may mean.
pub(crate) fn draw(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    pad: &Pad,
    window: Rect,
    found: &[NavPoint],
) {
    let inside = ui.window(window, title(&pad.entry), Some(Act::Nothing));
    let (top, rest) = inside.split_top(74.0);
    let (keys, bottom) = rest.split_bottom(58.0);
    let letters = pad.entry.keys() == Keys::Letters;
    field(ui, suite, pad, top, found);
    if letters {
        letter_keys(ui, suite, keys);
    } else {
        let (figures, controls) = match pad.entry {
            Entry::Code | Entry::Frequency(_) => keys.split_bottom(62.0),
            _ => (keys, Rect::new(0.0, 0.0, 0.0, 0.0)),
        };
        digit_keys(ui, pad, figures);
        match pad.entry {
            Entry::Code => transponder_modes(ui, suite, controls.inset(3.0)),
            Entry::Frequency(id) => radio_controls(ui, suite, id, controls.inset(3.0)),
            _ => {}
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
fn field(ui: &mut Ui<'_, '_, Act>, suite: &Suite, pad: &Pad, area: Rect, found: &[NavPoint]) {
    let look = ButtonLook::default().sized(11.0);
    let back = Rect::new(area.right() - 82.0, area.y + 2.0, 82.0, 62.0);
    ui.button(back, "Backspace", look, Act::Key(KeyCap::Backspace));
    let mut left = area.x;
    if let Entry::Point(what) = &pad.entry {
        let find = Rect::new(area.x, area.y + 2.0, 72.0, 62.0);
        ui.button(find, "Find", look, Act::Open(Popup::Find(*what)));
        left = find.right() + GAP;
    }
    let line = Rect::new(left, area.y + 2.0, back.x - left - GAP, 36.0);
    ui.canvas.fill(line, sim_glass::Rgba8::rgb(64, 68, 72));
    ui.canvas.frame(line, 1.5, Theme::EDGE);
    let shown = written(pad, suite);
    let unit = unit(&pad.entry, suite);
    let style = bold(19.0, Theme::CYAN).left();
    let y = line.centre().y;
    let predicted = found
        .first()
        .filter(|_| matches!(pad.entry, Entry::Point(_)) && !pad.typed.is_empty());
    let wide = ui.canvas.width(style, &shown);
    if pad.fresh && !shown.is_empty() {
        let behind = Rect::new(line.x + 5.0, line.y + 4.0, wide + 8.0, line.h - 8.0);
        ui.canvas.fill(behind, sim_glass::Rgba8::rgb(0, 86, 104));
    }
    // What the database completes is lettered dimmer than what was typed.
    let rest = predicted
        .and_then(|point| point.ident.strip_prefix(pad.typed.as_str()))
        .unwrap_or("");
    ui.canvas.runs(
        pt(line.x + 9.0, y),
        Align::Left,
        &[
            (style, shown.as_str()),
            (style.coloured(Theme::with_alpha(Theme::CYAN, 130)), rest),
            (style.sized(11.0), unit),
        ],
    );
    let caret = Rect::new(line.x + 11.0 + wide, line.y + 6.0, 2.5, line.h - 12.0);
    if !pad.fresh {
        ui.canvas.fill(caret, Theme::WHITE);
    }
    if let Some(point) = predicted {
        symbols::point(ui.canvas, pt(line.right() - 18.0, y), 9.0, point);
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
fn round_key(ui: &mut Ui<'_, '_, Act>, cell: Rect, label: &str, act: Option<Act>) {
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
    if pad.entry == Entry::Code {
        // A transponder code has no figure above seven.
        for index in 0..8_u8 {
            let place = [usize::from(index % 4), usize::from(index / 4)];
            let figure = char::from(b'0' + index);
            let cell = area.cell([4, 2], place, GAP);
            round_key(ui, cell, &figure.to_string(), digit(figure));
        }
        return;
    }
    for index in 0..9_u8 {
        let place = [usize::from(index % 3), usize::from(index / 3)];
        let figure = char::from(b'1' + index);
        let cell = area.cell([3, 4], place, GAP);
        round_key(ui, cell, &figure.to_string(), digit(figure));
    }
    round_key(ui, area.cell([3, 4], [1, 3], GAP), "0", digit('0'));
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

/// The controls of a radio beneath its keypad.
fn radio_controls(ui: &mut Ui<'_, '_, Act>, suite: &Suite, id: TunerId, area: Rect) {
    let (set, index) = match id {
        TunerId::Com(index) => (&suite.radios.com, index),
        TunerId::Nav(index) => (&suite.radios.nav, index),
    };
    let Some(tuner) = set.get(usize::from(index)) else {
        return;
    };
    let send = |command| Act::Send(Command::Radio(command));
    let quieter = RadioCommand::Volume(id, (tuner.volume - 0.05).max(0.0));
    let louder = RadioCommand::Volume(id, (tuner.volume + 0.05).min(1.0));
    let look = ButtonLook::default().sized(11.0);
    let cell = |column| area.cell([5, 1], [column, 0], GAP);
    ui.toggle(
        cell(0),
        "Squelch",
        tuner.squelch_open,
        look,
        send(RadioCommand::Squelch(id, !tuner.squelch_open)),
    );
    let com = matches!(id, TunerId::Com(_));
    ui.toggle(
        cell(1),
        "Monitor",
        tuner.monitoring,
        look.enabled(com),
        send(RadioCommand::Monitor(id, !tuner.monitoring)),
    );
    ui.button(cell(2), "Vol -", look, send(quieter));
    let level = cell(3);
    let text = format!("{:.0}%", tuner.volume * 100.0);
    ui.lines(level, &format!("Volume\n{text}"), bold(11.0, Theme::CYAN));
    ui.button(cell(4), "Vol +", look, send(louder));
}

/// The transponder's modes beneath its keypad.
fn transponder_modes(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let transponder = &suite.radios.transponder;
    let modes = [
        ("STBY", TransponderMode::Standby),
        ("ON", TransponderMode::On),
        ("ALT", TransponderMode::Altitude),
    ];
    let look = ButtonLook::default().sized(12.0);
    for (index, (name, mode)) in modes.into_iter().enumerate() {
        let cell = area.cell([4, 1], [index, 0], GAP);
        let act = Act::Send(Command::Radio(RadioCommand::Transponder(mode)));
        ui.toggle(cell, name, transponder.mode == mode, look, act);
    }
    let cell = area.cell([4, 1], [3, 0], GAP);
    let enter = Act::Enter(Entry::Text(TextFor::FlightId));
    ui.setting(
        cell,
        "Flight ID",
        &transponder.flight_id,
        look.sized(10.0),
        enter,
    );
}

/// What the present values offer beside typing.
fn shortcuts(ui: &mut Ui<'_, '_, Act>, suite: &Suite, pad: &Pad, area: Rect) {
    let select = |select| Act::SendClose(Command::Select(select));
    let grounded = suite.sensed.on_ground;
    let mut offered: Vec<(&str, Act, bool)> = match &pad.entry {
        Entry::Heading => vec![("Set To\nCurrent", select(Select::HeadingToCurrent), true)],
        Entry::Altitude => vec![("Set To\nCurrent", select(Select::AltitudeToCurrent), true)],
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
        Entry::Code => vec![
            (
                "VFR",
                Act::SendClose(Command::Radio(RadioCommand::VisualCode)),
                true,
            ),
            (
                "IDENT",
                Act::SendClose(Command::Radio(RadioCommand::Ident)),
                true,
            ),
        ],
        Entry::Frequency(id) => vec![
            ("Find", Act::Open(Popup::FindFrequency(*id)), true),
            (
                "XFER",
                Act::All(vec![Act::Key(KeyCap::Enter), swap(*id)]),
                true,
            ),
        ],
        Entry::Number(NumberFor::LimitAt(index)) => vec![(
            "Remove",
            Act::SendClose(Command::Plan(
                sim3x_avionics::suite::fms::PlanCommand::Limit(*index, None),
            )),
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

const fn swap(id: TunerId) -> Act {
    Act::Send(Command::Radio(RadioCommand::Swap(id)))
}
