//! The audio panel, and finding a frequency.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use crate::command::{AudioSwitch, Command, RadioCommand, TunerId};
use crate::navdata::{Airport, PointKind};
use crate::suite::radios::{Band, written};

use super::super::View;
use super::super::act::{Act, ListId, Tabs};
use super::super::forms::{self, GAP, Tile};
use super::super::style::{bold, plain};

fn send(command: RadioCommand) -> Act {
    Act::Send(Command::Radio(command))
}

/// A framed group of buttons under a name.
fn group(ui: &mut Ui<'_, '_, Act>, area: Rect, name: &str, columns: usize, tiles: Vec<Tile>) {
    let (title, body) = area.split_top(22.0);
    let y = title.centre().y;
    ui.canvas.frame(
        Rect::new(area.x, y, area.w, area.bottom() - y),
        1.5,
        Theme::RULE,
    );
    let style = bold(11.0, Theme::WHITE);
    let wide = ui.canvas.width(style, name) + 16.0;
    ui.canvas
        .fill(Rect::centred(title.centre(), wide, 18.0), Theme::WINDOW);
    ui.canvas.text(title.centre(), style, name);
    let rows = tiles.len().div_ceil(columns) as f32;
    let inside = body.inset(8.0);
    let tall = (inside.h - GAP * (rows - 1.0)) / rows;
    forms::grid(ui, inside, columns, tall, tiles);
}

/// The audio panel.
pub(super) fn audio(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Audio / Intercom", Some(Act::Nothing));
    let names = ["Radios", "Intercom", "Music Input"];
    let body = forms::tabs(ui, view.state, inside, Tabs::Audio, &names);
    match view.state.tab(Tabs::Audio) {
        0 => radios(ui, view, body),
        1 => intercom(ui, view, body),
        _ => music(ui, view, body),
    }
}

fn radios(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let audio = &view.suite.radios.audio;
    let [com1, com2] = audio.com_heard;
    let [nav1, nav2] = audio.nav_heard;
    let heard = |id, on: bool| send(RadioCommand::Hear(id, !on));
    let com = vec![
        Tile::new("COM 1", heard(TunerId::Com(0), com1)).lamp(com1),
        Tile::new("COM 2", heard(TunerId::Com(1), com2)).lamp(com2),
        Tile::new("COM 1\nMIC", send(RadioCommand::Microphone(0))).lamp(audio.mic == 0),
        Tile::new("COM 2\nMIC", send(RadioCommand::Microphone(1))).lamp(audio.mic == 1),
    ];
    let nav = vec![
        Tile::new("NAV 1", heard(TunerId::Nav(0), nav1)).lamp(nav1),
        Tile::new("NAV 2", heard(TunerId::Nav(1), nav2)).lamp(nav2),
    ];
    let half = area.w * 0.62;
    let left = Rect::new(area.x, area.y, half, 200.0);
    group(ui, left, "COM Radios", 2, com);
    let right = Rect::new(area.x + half + GAP, area.y, area.w - half - GAP, 200.0);
    group(ui, right, "NAV Radios", 1, nav);
    let switch = |switch| send(RadioCommand::Audio(switch));
    let marker = if audio.marker_high { "High" } else { "Low" };
    let others = vec![
        Tile::new("Speaker", switch(AudioSwitch::Speaker)).lamp(audio.speaker),
        Tile::new("Marker", switch(AudioSwitch::Marker)).lamp(audio.marker_heard),
        Tile::new("Marker\nSensitivity", switch(AudioSwitch::MarkerHigh)).value(marker),
    ];
    let below = Rect::new(area.x, area.y + 212.0, area.w, 110.0);
    group(ui, below, "Other", 3, others);
}

fn intercom(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let audio = &view.suite.radios.audio;
    let look = ButtonLook::default().sized(13.0);
    let volume = Rect::new(area.x, area.y, area.w, 210.0);
    let frame = volume.inset(4.0);
    let names = ["Pilot", "Copilot", "Passengers"];
    for (index, name) in (0_u8..).zip(names) {
        let Some(level) = audio.intercom_volume.get(usize::from(index)) else {
            continue;
        };
        let row = frame.cell([1, 3], [0, usize::from(index)], GAP);
        let (label, rest) = row.split_left(130.0);
        ui.canvas.text(
            pt(label.x + 6.0, label.centre().y),
            bold(13.0, Theme::WHITE).left(),
            name,
        );
        let (less, rest) = rest.split_left(60.0);
        let (bar, more) = rest.split_left(rest.w - 60.0);
        let to = |level: f32| send(RadioCommand::Intercom(index, level.clamp(0.0, 1.0)));
        ui.button(less.inset(3.0), "-", look, to(level - 0.05));
        ui.button(more.inset(3.0), "+", look, to(level + 0.05));
        let track = Rect::centred(bar.centre(), bar.w - 20.0, 10.0);
        ui.canvas.fill(track, Theme::RULE);
        let filled = Rect::new(track.x, track.y, track.w * level, track.h);
        ui.canvas.fill(filled, Theme::GREEN);
        let text = format!("{:.0}%", level * 100.0);
        ui.canvas.text(
            pt(bar.centre().x, bar.y + 14.0),
            bold(11.0, Theme::CYAN),
            &text,
        );
    }
    let switch = |switch| send(RadioCommand::Audio(switch));
    let isolation = vec![
        Tile::new("Pilot\nIsolate", switch(AudioSwitch::Copilot)).lamp(!audio.copilot_joined),
        Tile::new("Crew\nIsolate", switch(AudioSwitch::Passengers)).lamp(!audio.passengers_joined),
        Tile::new("Auto\nSquelch", switch(AudioSwitch::AutoSquelch)).lamp(audio.auto_squelch),
    ];
    let below = Rect::new(area.x, area.y + 222.0, area.w, 110.0);
    group(ui, below, "ICS Isolation", 3, isolation);
}

fn music(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let muted = view.suite.radios.audio.music_muted;
    let act = send(RadioCommand::Audio(AudioSwitch::Music));
    let tiles = vec![Tile::new("Music", act).lamp(!muted)];
    let top = Rect::new(area.x, area.y, area.w, 110.0);
    group(ui, top, "Music Input", 3, tiles);
}

/// The frequencies of the airports near, on the plan, and used lately.
pub(super) fn find(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, id: TunerId) {
    let com = matches!(id, TunerId::Com(_));
    let title = if com {
        "Find COM Frequency"
    } else {
        "Find NAV Frequency"
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let names = ["Nearest", "Flight Plan", "Recent"];
    let body = forms::tabs(ui, view.state, inside, Tabs::Find, &names);
    let rows = match view.state.tab(Tabs::Find) {
        0 => nearest(view, com),
        1 => planned(view, com),
        _ => recent(view, id),
    };
    if rows.is_empty() {
        forms::nothing(ui, body, "No Frequencies");
        return;
    }
    let place = (ListId::Popup, body, 46.0);
    forms::list(ui, view.state, place, rows.len(), |ui, index, cell| {
        if let Some((name, khz)) = rows.get(index) {
            frequency(ui, cell.inset(2.0), name, *khz, id);
        }
    });
}

/// A row with a station and its frequency, which becomes the standby when pressed.
pub(crate) fn frequency(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, khz: u32, id: TunerId) {
    ui.button_body(cell, ButtonLook::default());
    let y = cell.centre().y;
    let style = plain(12.5, Theme::WHITE).left();
    ui.canvas
        .text_within(pt(cell.x + 10.0, y), style, cell.w - 130.0, name);
    let band = match id {
        TunerId::Com(_) => Band::Com,
        TunerId::Nav(_) => Band::Nav,
    };
    ui.canvas.runs(
        pt(cell.right() - 10.0, y),
        Align::Right,
        &[(bold(14.0, Theme::CYAN), &written(khz, band))],
    );
    let tune = Command::Radio(RadioCommand::Standby(id, khz));
    ui.hit(cell, Act::All(vec![Act::Send(tune), Act::CloseAll]));
}

fn of_airport(airport: &Airport, com: bool, rows: &mut Vec<(String, u32)>) {
    let band = if com { Band::Com } else { Band::Nav };
    let tuned = airport.frequencies.iter().filter(|f| band.tunes(f.khz));
    rows.extend(tuned.map(|f| (format!("{}  {}", airport.point.ident, f.service), f.khz)));
}

fn nearest(view: &View<'_>, com: bool) -> Vec<(String, u32)> {
    let mut rows = Vec::new();
    for airport in &view.cache.airports {
        of_airport(airport, com, &mut rows);
    }
    if !com {
        let near = view.suite.sensed.gps.map(|fix| fix.at);
        let vors = near.map(|at| view.db.nearest(PointKind::Vor, at, 15));
        let vors = vors.unwrap_or_default();
        rows.extend(vors.into_iter().filter_map(|vor| {
            let khz = vor.khz?;
            Some((format!("{}  {}", vor.ident, vor.name), khz))
        }));
    }
    rows
}

fn planned(view: &View<'_>, com: bool) -> Vec<(String, u32)> {
    let mut rows = Vec::new();
    for point in &view.suite.fms.plan.points {
        let point = &point.point;
        if point.kind == PointKind::Airport {
            if let Some(airport) = view.db.airport(&point.ident) {
                of_airport(&airport, com, &mut rows);
            }
        } else if let (false, Some(khz)) = (com, point.khz) {
            rows.push((format!("{}  {}", point.ident, point.name), khz));
        }
    }
    rows
}

fn recent(view: &View<'_>, id: TunerId) -> Vec<(String, u32)> {
    let (set, index) = match id {
        TunerId::Com(index) => (&view.suite.radios.com, index),
        TunerId::Nav(index) => (&view.suite.radios.nav, index),
    };
    let Some(tuner) = set.get(usize::from(index)) else {
        return Vec::new();
    };
    let named = |khz: &u32| {
        let name = view.cache.stations.get(khz).cloned();
        (name.unwrap_or_default(), *khz)
    };
    tuner.recent_khz.iter().map(named).collect()
}
