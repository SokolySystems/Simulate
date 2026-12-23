//! The audio panel, and the windows the radios need beside the one they are tuned in.

mod find;
mod own;

pub(super) use find::find;
pub(crate) use find::frequency;

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::{AudioSwitch, Command, RadioCommand, TunerId};
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::radios::Isolation;

use super::super::View;
use super::super::act::{Act, Channel, Entry, Pad, Popup, RadioWindow, Tabs};
use super::super::forms::{self, GAP, Tile};
use super::super::level::{self, Level};
use super::super::pad::radio_name;
use super::super::state::State;
use super::super::style::bold;

fn send(command: RadioCommand) -> Act {
    Act::Send(Command::Radio(command))
}

fn switch(switch: AudioSwitch) -> Act {
    send(RadioCommand::Audio(switch))
}

/// A framed group of buttons under a name.
pub(crate) fn group(
    ui: &mut Ui<'_, '_, Act>,
    area: Rect,
    name: &str,
    columns: usize,
    tiles: Vec<Tile>,
) {
    let inside = frame(ui, area, name);
    let rows = tiles.len().div_ceil(columns) as f32;
    let tall = (inside.h - GAP * (rows - 1.0)) / rows;
    forms::grid(ui, inside, columns, tall, tiles);
}

/// A frame with a name in its upper edge. Returns what is inside.
fn frame(ui: &mut Ui<'_, '_, Act>, area: Rect, name: &str) -> Rect {
    let (title, body) = area.split_top(22.0);
    let y = title.centre().y;
    let edge = Rect::new(area.x, y, area.w, area.bottom() - y);
    ui.canvas.frame(edge, 1.5, Theme::RULE);
    let style = bold(11.0, Theme::WHITE);
    let wide = ui.canvas.width(style, name) + 16.0;
    ui.canvas
        .fill(Rect::centred(title.centre(), wide, 18.0), Theme::WINDOW);
    ui.canvas.text(title.centre(), style, name);
    body.inset(8.0)
}

/// Size of one of these windows.
pub(super) fn size(window: &RadioWindow) -> [f32; 2] {
    match window {
        RadioWindow::Volume(_) => [420.0, 118.0],
        RadioWindow::Choose(_) => [400.0, 250.0],
        RadioWindow::MoreRadios => [440.0, 236.0],
        RadioWindow::MoreIntercom => [440.0, 380.0],
        RadioWindow::Find(_) | RadioWindow::Airport(..) | RadioWindow::Own(_) => [548.0, 660.0],
    }
}

/// Draws one of these windows.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, which: &RadioWindow) {
    match which {
        RadioWindow::MoreRadios => more_radios(ui, view, window),
        RadioWindow::MoreIntercom => more_intercom(ui, view, window),
        RadioWindow::Volume(level) => volume(ui, view, window, *level),
        RadioWindow::Find(id) => find(ui, view, window, *id),
        RadioWindow::Choose(channel) => choose(ui, window, channel),
        RadioWindow::Airport(id, ident) => find::airport(ui, view, window, *id, ident),
        RadioWindow::Own(id) => own::edit(ui, view, window, *id),
    }
}

/// The audio panel. The aircraft has neither a telephone nor music, so it has no tabs for
/// them.
pub(super) fn audio(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Audio / Intercom", Some(Act::Nothing));
    let names = ["Radios", "Intercom"];
    let body = forms::tabs(ui, view.state, inside, Tabs::Audio, &names);
    if view.state.tab(Tabs::Audio) == 0 {
        radios(ui, view, body);
    } else {
        intercom(ui, view, body);
    }
}

/// `Back` at the left and the way to what else there is at the right of the foot.
fn foot(ui: &mut Ui<'_, '_, Act>, area: Rect, more: RadioWindow) {
    let (_, strip) = area.split_bottom(60.0);
    let look = sim_glass::ButtonLook::default().sized(12.0);
    let wide = 150.0;
    let left = Rect::new(strip.x + 6.0, strip.y, wide, strip.h);
    ui.button(left, "Back", look, Act::Close);
    let right = Rect::new(strip.right() - wide - 6.0, strip.y, wide, strip.h);
    let act = Act::Open(Popup::Radio(more));
    ui.button(right, "More\nOptions...", look, act);
}

fn radios(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let audio = &view.suite.radios.audio;
    let [com1, com2] = audio.com_selected();
    let [nav1, nav2] = audio.nav_heard;
    let half = area.w * 0.64;
    let left = Rect::new(area.x, area.y, half, 270.0);
    let com = frame(ui, left, "COM Radios");
    let hear = |id, on: bool| send(RadioCommand::Hear(id, !on));
    let talk = |index| send(RadioCommand::Microphone(index));
    // While the radios are split each pilot has one, and nothing is left to select.
    let tiles = vec![
        Tile::new("COM 1", hear(TunerId::Com(0), com1)).lamp(com1),
        Tile::new("COM 2", hear(TunerId::Com(1), com2)).lamp(com2),
        Tile::new("COM 1\nMIC", talk(0)).lamp(audio.keys(0)),
        Tile::new("COM 2\nMIC", talk(1)).lamp(audio.keys(1)),
    ];
    forms::grid(ui, com, 2, 74.0, tiles);
    let below = Rect::new(com.x, com.y + 160.0, com.w, 74.0);
    let split = Rect::centred(below.centre(), below.w / 2.0, below.h);
    let tile = Tile::new("Split\nCOM", switch(AudioSwitch::Split)).lamp(audio.split);
    tile.draw(ui, split);

    let right = Rect::new(area.x + half + GAP, area.y, area.w - half - GAP, 190.0);
    let nav = vec![
        Tile::new("NAV 1", hear(TunerId::Nav(0), nav1)).lamp(nav1),
        Tile::new("NAV 2", hear(TunerId::Nav(1), nav2)).lamp(nav2),
    ];
    group(ui, right, "NAV Radios", 1, nav);
    let marker = Rect::new(right.x + 8.0, right.bottom() + 8.0, right.w - 16.0, 72.0);
    let act = switch(AudioSwitch::Marker);
    let tile = Tile::new("Marker\nBeacon", act).lamp(audio.marker_heard);
    tile.draw(ui, marker);
    foot(ui, area, RadioWindow::MoreRadios);
}

fn more_radios(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let audio = &view.suite.radios.audio;
    let inside = ui.window(window, "Radios", Some(Act::Nothing));
    let sensitivity = if audio.marker_high { "High" } else { "Low" };
    let tiles = vec![
        Tile::new("Marker Sensitivity", switch(AudioSwitch::MarkerHigh)).value(sensitivity),
        Tile::new(
            "COM Receive\nMonitor Mute",
            switch(AudioSwitch::MonitorMute),
        )
        .lamp(audio.monitor_mute),
        Tile::new("Back", Act::Close),
        Tile::new("Speaker", switch(AudioSwitch::Speaker)).lamp(audio.speaker),
    ];
    forms::grid(ui, inside.inset(6.0), 2, 84.0, tiles);
}

fn intercom(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let audio = &view.suite.radios.audio;
    let volumes = frame(ui, Rect::new(area.x, area.y, area.w, 210.0), "ICS Volume");
    let wide = (volumes.w - GAP) / 2.0;
    let places = [
        (volumes.x, volumes.y),
        (volumes.x + wide + GAP, volumes.y),
        (volumes.centre().x - wide / 2.0, volumes.y + 88.0),
    ];
    for (who, (x, y)) in (0_u8..).zip(places) {
        let level = Level::Intercom(who);
        let open = Act::Open(Popup::Radio(RadioWindow::Volume(level)));
        let tile = Tile::new(&level.name(), open).value(level.percent(view.suite));
        tile.draw(ui, Rect::new(x, y, wide, 80.0));
    }
    let isolate = |who| {
        let on = audio.isolation == who;
        let next = if on { Isolation::None } else { who };
        (send(RadioCommand::Isolate(next)), on)
    };
    let (pilot, pilot_on) = isolate(Isolation::Pilot);
    let (crew, crew_on) = isolate(Isolation::Crew);
    let tiles = vec![
        Tile::new("Pilot\nIsolate", pilot).lamp(pilot_on),
        Tile::new("Crew\nIsolate", crew).lamp(crew_on),
    ];
    let below = Rect::new(area.x, area.y + 222.0, area.w, 116.0);
    group(ui, below, "ICS Isolation", 2, tiles);
    foot(ui, area, RadioWindow::MoreIntercom);
}

fn more_intercom(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let audio = &view.suite.radios.audio;
    let inside = ui.window(window, "Intercom", Some(Act::Nothing));
    let directions = vec![
        Tile::new("Radio\n3D Audio", switch(AudioSwitch::Radio3d)).lamp(audio.radio_3d),
        Tile::new("ICS\n3D Audio", switch(AudioSwitch::Intercom3d)).lamp(audio.intercom_3d),
    ];
    let above = Rect::new(inside.x, inside.y, inside.w, 122.0);
    group(ui, above, "3D Audio", 2, directions);
    let act = switch(AudioSwitch::RadioMutesIntercom);
    let muting = Tile::new("Radio\nMutes ICS", act).lamp(audio.radio_mutes_intercom);
    let below = Rect::new(inside.x, inside.y + 134.0, inside.w, 122.0);
    let framed = frame(ui, below, "Muting");
    let wide = framed.w / 2.0;
    muting.draw(ui, Rect::centred(framed.centre(), wide, framed.h));
    let back = pt(inside.centre().x, inside.bottom() - 32.0);
    Tile::new("Back", Act::Close).draw(ui, Rect::centred(back, 150.0, 56.0));
}

fn volume(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, level: Level) {
    let title = format!("{} Volume  {}", level.name(), level.percent(view.suite));
    let inside = ui.window(window, &title, Some(Act::Nothing));
    level::slider(ui, view, inside, level);
}

/// Asks which radio gets a frequency.
fn choose(ui: &mut Ui<'_, '_, Act>, window: Rect, channel: &Channel) {
    let radios: [fn(u8) -> TunerId; 2] = [TunerId::Com, TunerId::Nav];
    let [com, nav] = radios;
    let (title, id) = if find::is_nav(channel.khz) {
        ("Select NAV Radio", nav)
    } else {
        ("Select COM Radio", com)
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let row = Rect::new(inside.x, inside.y, inside.w, 48.0);
    find::station(ui, row, &channel.name, channel.khz);
    let tiles = [0_u8, 1]
        .map(|index| {
            let tune = RadioCommand::Standby(id(index), channel.khz);
            let act = Act::SendClose(Command::Radio(tune));
            Tile::new(&radio_name(id(index)), act)
        })
        .to_vec();
    let body = Rect::new(inside.x, inside.y + 58.0, inside.w, 70.0);
    forms::grid(ui, body, 2, 70.0, tiles);
    let cancel = Rect::centred(pt(inside.centre().x, inside.bottom() - 26.0), 150.0, 50.0);
    Tile::new("Cancel", Act::Close).draw(ui, cancel);
}

/// Asks which radio gets the frequency `khz` of `name`.
pub(crate) fn choose_radio(name: &str, khz: u32) -> Popup {
    Popup::Radio(RadioWindow::Choose(Channel {
        name: name.to_owned(),
        khz,
    }))
}

/// Whether two windows are the same one of the bar's, whatever has been typed in them.
fn is_same(one: &Popup, other: &Popup) -> bool {
    match (one, other) {
        (Popup::Audio, Popup::Audio) => true,
        (Popup::Pad(one), Popup::Pad(other)) => one.entry == other.entry,
        _ => false,
    }
}

/// Whether a window belongs to a button of the bar.
const fn is_of_bar(popup: &Popup) -> bool {
    matches!(
        popup,
        Popup::Audio
            | Popup::Pad(Pad {
                entry: Entry::Code | Entry::Frequency(_),
                ..
            })
    )
}

impl State {
    /// Opens a window of the bar, or closes it when it is the one that is open. Only one
    /// of them is open at a time.
    pub(crate) fn turn_over(&mut self, popup: Popup) {
        let open = self.popups.iter().position(is_of_bar);
        let same = open
            .and_then(|at| self.popups.get(at))
            .is_some_and(|there| is_same(there, &popup));
        if let Some(at) = open {
            self.popups.truncate(at);
        }
        if same {
            self.fresh_popup();
        } else {
            self.open(popup);
        }
    }

    /// Shows the frequencies of the airport that was typed, for radio `id`.
    pub(crate) fn open_airport(&mut self, id: TunerId, point: &NavPoint) {
        if point.kind == PointKind::Airport {
            self.popups.pop();
            self.open(Popup::Radio(RadioWindow::Airport(id, point.ident.clone())));
        } else {
            self.refused = Some("Enter an airport");
        }
    }
}
