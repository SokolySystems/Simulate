//! The windows a radio is tuned in and a code is set in.

use sim_glass::{Align, ButtonLook, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::suite::radios::{Band, TransponderMode, Tuner, UserFrequencyCommand, written};

use super::super::View;
use super::super::act::{Act, Entry, KeyCap, Pad, Popup, RadioWindow, TextFor};
use super::super::forms::Tile;
use super::super::level::{Level, squelch};
use super::super::style::{bold, narrow};
use super::draw::round_key;
use super::meaning::khz;

/// Gap between keys.
const GAP: f32 = 6.0;
/// Height of the buttons at the foot.
const FOOT: f32 = 56.0;

/// Whether `entry` has a window of its own here.
pub(super) const fn has_window(entry: &Entry) -> bool {
    matches!(entry, Entry::Code | Entry::Frequency(_))
}

/// Size of the window.
pub(super) fn size(entry: &Entry) -> [f32; 2] {
    match entry {
        Entry::Code => [440.0, 520.0],
        _ => [440.0, 560.0],
    }
}

/// `COM 1`, `NAV 2`.
pub(crate) fn name(id: TunerId) -> String {
    match id {
        TunerId::Com(index) => format!("COM {}", index + 1),
        TunerId::Nav(index) => format!("NAV {}", index + 1),
    }
}

/// Whether something else than the present value has been dialled.
fn changed(pad: &Pad, suite: &Suite) -> bool {
    pad.typed != super::prefill::present(&pad.entry, suite, pad.worked)
}

/// Draws the window of `pad`.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, window: Rect) {
    match pad.entry {
        Entry::Frequency(id) => frequency(ui, view, pad, id, window),
        _ => transponder(ui, view, pad, window),
    }
}

/// The dialled value on its plate, with a name above it and a note beneath.
struct Dialled<'a> {
    name: &'a str,
    value: &'a str,
    note: &'a str,
    /// It stands out in green.
    lit: bool,
}

fn dialled(ui: &mut Ui<'_, '_, Act>, pad: &Pad, area: Rect, what: &Dialled<'_>) {
    let middle = area.centre();
    let label = bold(11.0, Theme::WHITE);
    ui.canvas
        .text_within(pt(middle.x, area.y + 8.0), label, area.w, what.name);
    let plate = Rect::centred(pt(middle.x, area.y + 34.0), 134.0, 30.0);
    ui.canvas.fill(plate, Rgba8::rgb(150, 156, 160));
    let style = bold(17.0, Theme::BLACK);
    let wide = ui.canvas.width(style, what.value);
    let ground = if what.lit {
        Theme::GREEN
    } else {
        Rgba8::rgb(84, 214, 232)
    };
    let behind = Rect::centred(plate.centre(), (wide + 14.0).max(30.0), plate.h - 6.0);
    ui.canvas.fill(behind, ground);
    ui.canvas
        .runs(plate.centre(), Align::Centre, &[(style, what.value)]);
    if !pad.fresh {
        let caret = Rect::new(
            plate.centre().x + wide / 2.0 + 3.0,
            plate.y + 6.0,
            2.5,
            18.0,
        );
        ui.canvas.fill(caret, Theme::BLACK);
    }
    let note = narrow(11.0, Theme::WHITE);
    ui.canvas
        .text_within(pt(middle.x, area.y + 60.0), note, area.w, what.note);
}

/// The top of the window: a button, the value, the backspace key.
fn head(ui: &mut Ui<'_, '_, Act>, pad: &Pad, area: Rect, other: (&str, Act), what: &Dialled<'_>) {
    let look = ButtonLook::default().sized(11.0);
    let left = Rect::new(area.x, area.y + 2.0, 82.0, 62.0);
    let (label, act) = other;
    ui.button(left, label, look, act);
    let right = Rect::new(area.right() - 82.0, area.y + 2.0, 82.0, 62.0);
    ui.button(right, "Backspace", look, Act::Key(KeyCap::Backspace));
    let between = Rect::new(
        left.right() + GAP,
        area.y,
        right.x - left.right() - 2.0 * GAP,
        area.h,
    );
    dialled(ui, pad, between, what);
}

fn figure(ui: &mut Ui<'_, '_, Act>, cell: Rect, figure: u8) {
    let letter = char::from(b'0' + figure);
    let act = Some(Act::Key(KeyCap::Type(letter)));
    round_key(ui, cell, &letter.to_string(), act);
}

/// What has been dialled, as a frequency is read.
fn read(pad: &Pad) -> String {
    match (pad.typed.get(..3), pad.typed.get(3..)) {
        (Some(whole), Some(rest)) if !rest.is_empty() => format!("{whole}.{rest}"),
        _ => pad.typed.clone(),
    }
}

fn frequency(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, id: TunerId, window: Rect) {
    let inside = ui.window(window, &name(id), Some(Act::Nothing));
    let Some(tuner) = view.suite.radios.tuner(id) else {
        return;
    };
    let (top, rest) = inside.split_top(74.0);
    let (keys, foot) = rest.split_bottom(FOOT + 4.0);
    let value = read(pad);
    let station = khz(&pad.typed).and_then(|khz| view.cache.stations.get(&khz));
    let what = Dialled {
        name: "Standby Frequency",
        value: &value,
        note: station.map_or("", String::as_str),
        lit: tuner.squelch_open,
    };
    let find = ("Find", Act::Open(Popup::Radio(RadioWindow::Find(id))));
    head(ui, pad, top, find, &what);
    let middle = Rect::centred(keys.centre(), 270.0, keys.h);
    for index in 0..9_u8 {
        let place = [usize::from(index % 3), usize::from(index / 3)];
        figure(ui, middle.cell([3, 4], place, GAP), index + 1);
    }
    let last = middle.cell([3, 4], [1, 3], GAP);
    figure(ui, last, 0);
    if let TunerId::Com(index) = id {
        com_controls(ui, view.suite, index, tuner, keys);
    }
    frequency_foot(ui, view, pad, id, foot);
}

/// The squelch and the volume, beside the lowest key.
fn com_controls(ui: &mut Ui<'_, '_, Act>, suite: &Suite, index: u8, tuner: &Tuner, keys: Rect) {
    let look = ButtonLook::default().sized(12.0);
    let left = Rect::new(keys.x, keys.bottom() - 66.0, 92.0, 60.0);
    let act = Act::Send(squelch(index, tuner));
    ui.toggle(left, "Squelch", tuner.squelch_open, look, act);
    let right = Rect::new(keys.right() - 92.0, left.y, 92.0, 60.0);
    let level = Level::Com(index);
    let open = Act::Open(Popup::Radio(RadioWindow::Volume(level)));
    ui.setting(right, "Volume", &level.percent(suite), look, open);
}

/// The button that leaves: `Back` while nothing has changed.
fn leave(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, cell: Rect) {
    let label = if changed(pad, view.suite) {
        "Cancel"
    } else {
        "Back"
    };
    ui.button(cell, label, ButtonLook::default().sized(12.0), Act::Close);
}

fn frequency_foot(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, id: TunerId, area: Rect) {
    let look = ButtonLook::default().sized(12.0);
    let foot = Rect::new(area.x, area.y + 4.0, area.w, FOOT);
    // A navigation receiver has nothing to monitor.
    let columns = if matches!(id, TunerId::Com(_)) { 4 } else { 3 };
    let cell = |column| foot.cell([columns, 1], [column, 0], GAP);
    leave(ui, view, pad, cell(0));
    if let (TunerId::Com(_), Some(tuner)) = (id, view.suite.radios.tuner(id)) {
        let listen = RadioCommand::Monitor(id, !tuner.monitoring);
        let act = Act::Send(Command::Radio(listen));
        ui.toggle(cell(1), "Monitor", tuner.monitoring, look, act);
    }
    let transfer = Act::Key(KeyCap::Transfer);
    ui.button(cell(columns - 2), "XFER", look, transfer);
    let enter = Act::Key(KeyCap::Enter);
    ui.button(cell(columns - 1), "Enter", look.focused(true), enter);
}

fn transponder(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, pad: &Pad, window: Rect) {
    let radio = &view.suite.radios.transponder;
    let inside = ui.window(window, "Transponder", Some(Act::Nothing));
    let (top, rest) = inside.split_top(74.0);
    let (rest, foot) = rest.split_bottom(FOOT + 4.0);
    let (rest, identity) = rest.split_bottom(64.0);
    let (keys, modes) = rest.split_bottom(96.0);
    let visual = RadioCommand::VisualCode;
    let visual = ("VFR", Act::SendClose(Command::Radio(visual)));
    let what = Dialled {
        name: "",
        value: &pad.typed,
        note: "",
        lit: false,
    };
    head(ui, pad, top, visual, &what);
    for index in 0..8_u8 {
        let place = [usize::from(index % 4), usize::from(index / 4)];
        figure(ui, keys.cell([4, 2], place, GAP), index);
    }
    self::modes(ui, view.suite, modes);

    let look = ButtonLook::default().sized(12.0);
    let row = Rect::new(identity.x, identity.y + 4.0, identity.w, 56.0);
    let enter = Act::Enter(Entry::Text(TextFor::FlightId));
    let half = |column| row.cell([2, 1], [column, 0], GAP);
    ui.setting(half(0), "Flight ID", &radio.flight_id, look, enter);
    let sent = if radio.broadcasts {
        "Enabled"
    } else {
        "Disabled"
    };
    let turn = RadioCommand::Broadcast(!radio.broadcasts);
    let act = Act::Send(Command::Radio(turn));
    ui.setting(half(1), "ADS-B Transmit", sent, look, act);

    let foot = Rect::new(foot.x, foot.y + 4.0, foot.w, FOOT);
    let cell = |column| foot.cell([3, 1], [column, 0], GAP);
    leave(ui, view, pad, cell(0));
    let able = look.enabled(radio.mode != TransponderMode::Standby);
    if changed(pad, view.suite) {
        ui.button(cell(1), "ENT+ID", able, Act::Key(KeyCap::EnterIdent));
    } else {
        let ident = Act::Send(Command::Radio(RadioCommand::Ident));
        ui.toggle(cell(1), "IDENT", radio.ident_s > 0.0, able, ident);
    }
    let enter = Act::Key(KeyCap::Enter);
    ui.button(cell(2), "Enter", look.focused(true), enter);
}

/// The modes in their frame.
fn modes(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let automatic = if suite.sensed.on_ground { "GND" } else { "ALT" };
    let modes = [
        ("STBY", TransponderMode::Standby),
        ("ON", TransponderMode::On),
        (automatic, TransponderMode::Altitude),
    ];
    let now = suite.radios.transponder.mode;
    let tiles = modes
        .into_iter()
        .map(|(name, mode)| {
            let act = Act::Send(Command::Radio(RadioCommand::Transponder(mode)));
            Tile::new(name, act).lamp(now == mode)
        })
        .collect();
    super::super::popup::group(ui, area, "Mode", 3, tiles);
}

impl Pad {
    /// Tunes a frequency with a knob: the outer ring turns the megahertz, the inner one
    /// the channel. `false` when something else is being dialled.
    pub(super) fn tune(&mut self, inner: bool, clicks: i32) -> bool {
        let band = match self.entry {
            Entry::Frequency(TunerId::Com(_)) => Band::Com,
            Entry::Frequency(TunerId::Nav(_)) => Band::Nav,
            _ => return false,
        };
        let dialled = khz(&self.typed).filter(|khz| band.tunes(*khz));
        let from = dialled.unwrap_or(match band {
            Band::Com => 118_000,
            Band::Nav => 108_000,
        });
        let khz = if inner {
            band.turned_channel(from, clicks)
        } else {
            band.turned_mhz(from, clicks)
        };
        self.typed = written(khz, band).replace('.', "");
        self.fresh = true;
        true
    }
}

/// Puts what was dialled into use at once, if the radio takes it.
pub(super) fn transfer(act: Act) -> Act {
    match act {
        Act::SendClose(Command::Radio(RadioCommand::Standby(id, khz))) => {
            Act::SendClose(Command::Radio(RadioCommand::Active(id, khz)))
        }
        other => other,
    }
}

/// Identifies with the code that was dialled.
pub(super) fn with_ident(act: Act) -> Act {
    match act {
        Act::SendClose(command) => Act::All(vec![
            Act::Send(command),
            Act::SendClose(Command::Radio(RadioCommand::Ident)),
        ]),
        other => other,
    }
}

/// What entering the frequency of one of the crew's own does.
pub(super) fn own(index: usize, band: Band, typed: &str) -> Result<Act, &'static str> {
    let khz = khz(typed)
        .filter(|khz| band.tunes(*khz))
        .ok_or("Invalid frequency")?;
    let tune = UserFrequencyCommand::Tune(index, khz);
    Ok(Act::SendClose(Command::Radio(RadioCommand::User(tune))))
}
