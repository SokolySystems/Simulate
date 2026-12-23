//! The track log, the tracks saved from it and the window that saves one.

use sim_glass::{Align, ButtonLook, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::calendar::{DAY_S, Date};
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::track::{TrackCommand, TrackPart};
use sim3x_avionics::suite::settings::{TimeFormat, TrackColour};

use super::super::super::View;
use super::super::super::act::{Act, Entry, ListId, Popup, SavePart, TextFor, Tool};
use super::super::super::fields::{dated, offset_s};
use super::super::super::forms::{self, Row, Tile};
use super::super::super::style::bold;
use super::flight_log::titled;

fn send(command: TrackCommand) -> Act {
    Act::Send(Command::Log(LogCommand::Track(command)))
}

/// How full the memory of the active track is, and the saved tracks.
pub(super) fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let log = &view.suite.logs.track;
    let (head, body) = area.split_top(34.0);
    let used = log.used_percent();
    let y = head.centre().y;
    let style = bold(12.0, Theme::WHITE);
    let name = "Active Track Memory Used";
    ui.canvas.text(pt(head.x + 8.0, y), style.left(), name);
    let bar = Rect::new(head.x + head.w * 0.48, y - 8.0, head.w * 0.38, 16.0);
    let filled = bar.w * (used / 100.0).clamp(0.0, 1.0) as f32;
    let full = Rect::new(bar.x, bar.y, filled, bar.h);
    ui.canvas.fill(full, Theme::GREEN);
    ui.canvas.frame(bar, 1.5, Theme::EDGE);
    let percent = format!("{used:.0}%");
    ui.canvas
        .text(pt(head.right() - 8.0, y), style.right(), &percent);
    if log.saved.is_empty() {
        forms::nothing(ui, body, "No Saved Tracks");
        return;
    }
    let place = (ListId::Popup, body, 52.0);
    forms::list(ui, view.state, place, log.saved.len(), |ui, index, cell| {
        let Some(track) = log.saved.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let y = cell.centre().y;
        let style = bold(14.0, Theme::WHITE);
        if track.shown {
            let [red, green, blue] = track.colour.rgb();
            let from = pt(cell.x + 12.0, cell.bottom() - 7.0);
            let to = pt(cell.x + 90.0, cell.bottom() - 7.0);
            ui.canvas.line(from, to, 3.0, Rgba8::rgb(red, green, blue));
        }
        ui.canvas.text_within(
            pt(cell.x + 12.0, y),
            style.left(),
            cell.w * 0.6,
            &track.name,
        );
        let points = track.trail.len().to_string();
        ui.canvas.runs(
            pt(cell.right() - 12.0, y),
            Align::Right,
            &[(style, &points), (style.sized(11.0), " Points")],
        );
        ui.hit(cell, Act::Open(Popup::Tool(Tool::SavedTrack(index))));
    });
}

/// The menu of the list.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let log = &view.suite.logs.track;
    let mut rows = Vec::new();
    if !log.active.is_empty() {
        let save = Popup::Tool(Tool::SaveTrack(SavePart::Entire));
        rows.push(Row::Button(
            "Save Active Track".to_owned(),
            Act::Instead(save),
        ));
        let sure = Popup::asking("Clear the active track?", send(TrackCommand::Clear));
        rows.push(Row::Button(
            "Clear Active Track".to_owned(),
            Act::Instead(sure),
        ));
    }
    if !log.saved.is_empty() {
        let sure = Popup::asking("Delete all saved tracks?", send(TrackCommand::DeleteAll));
        rows.push(Row::Button(
            "Delete All Saved Tracks".to_owned(),
            Act::Instead(sure),
        ));
    }
    rows
}

/// A saved track: its name, its colour and whether the map shows it.
pub(super) fn saved(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, index: usize) {
    let Some(track) = view.suite.logs.track.saved.get(index) else {
        forms::nothing(ui, area, "No such track");
        return;
    };
    let colours = TrackColour::ALL.map(|colour| {
        let act = send(TrackCommand::Colour(index, colour));
        let act = Act::All(vec![act, Act::Close]);
        (colour.name().to_owned(), act)
    });
    let chosen = TrackColour::ALL.iter().position(|c| *c == track.colour);
    let show = send(TrackCommand::Show(index, !track.shown));
    let rows = [
        Row::typed(
            "Name",
            track.name.clone(),
            Entry::Text(TextFor::TrackName(index)),
        ),
        Row::choice("Color", chosen.unwrap_or_default(), colours.to_vec()),
        Row::switch("Show on Map", track.shown, show),
        Row::Fact("Points".to_owned(), track.trail.len().to_string()),
    ];
    forms::form(ui, view.state, ListId::Popup, area, &rows);
}

/// Its menu.
pub(super) fn saved_menu(view: &View<'_>, index: usize) -> Vec<Row> {
    let Some(track) = view.suite.logs.track.saved.get(index) else {
        return Vec::new();
    };
    let delete = send(TrackCommand::Delete(index));
    let gone = Act::All(vec![delete, Act::Close]);
    let question = format!("Delete {}?", track.name);
    vec![Row::Button(
        "Delete Saved Track".to_owned(),
        Act::Instead(Popup::asking(question, gone)),
    )]
}

/// Seconds the pilot's days begin after those of universal time.
fn day_offset_s(suite: &Suite) -> f64 {
    if suite.settings.time.format == TimeFormat::Utc {
        0.0
    } else {
        offset_s(suite)
    }
}

/// Today by the pilot's clock.
fn today(suite: &Suite) -> Date {
    Date::of(suite.sensed.utc_s.unwrap_or_default() + day_offset_s(suite))
}

/// What the avionics are asked to save.
fn part(suite: &Suite, part: SavePart) -> TrackPart {
    match part {
        SavePart::Entire => TrackPart::Entire,
        SavePart::PastDay => TrackPart::PastDay,
        SavePart::PastWeek => TrackPart::PastWeek,
        SavePart::Flight(index) => TrackPart::Flight(index),
        SavePart::Dates([first, last]) => {
            let begins = |date: Date| date.begins_s().unwrap_or_default() - day_offset_s(suite);
            TrackPart::Dates([begins(first), begins(last) + DAY_S])
        }
    }
}

/// The window that saves a part of the active track.
pub(super) fn save(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, chosen: SavePart) {
    let suite = view.suite;
    let turn = |part| Act::Instead(Popup::Tool(Tool::SaveTrack(part)));
    let pick = |part| Act::All(vec![Act::Close, turn(part)]);
    let day = today(suite);
    let parts = [
        ("Entire Active Track", SavePart::Entire),
        ("Past 24 Hours", SavePart::PastDay),
        ("Past 7 Days", SavePart::PastWeek),
        ("Selected Flight", SavePart::Flight(0)),
        ("Selected Dates", SavePart::Dates([day, day])),
    ];
    let place = match chosen {
        SavePart::Entire => 0,
        SavePart::PastDay => 1,
        SavePart::PastWeek => 2,
        SavePart::Flight(_) => 3,
        SavePart::Dates(_) => 4,
    };
    let options = parts.map(|(name, part)| (name.to_owned(), pick(part)));
    let mut rows = vec![Row::choice("Track", place, options.to_vec())];
    match chosen {
        SavePart::Flight(index) => {
            let flights = (0..).map_while(|line| suite.logs.flights.listed(line));
            let options: Vec<_> = flights
                .enumerate()
                .map(|(line, flight)| (titled(suite, flight), pick(SavePart::Flight(line))))
                .collect();
            if options.is_empty() {
                rows.push(Row::Fact("Flight".to_owned(), "No Flights".to_owned()));
            } else {
                rows.push(Row::choice("Flight", index, options));
            }
        }
        SavePart::Dates([first, last]) => {
            let moved = |date: Date, days: f64| {
                let begins = date.begins_s().unwrap_or_default();
                // The noon of a day is on that day however it is rounded.
                Date::of(begins + (days + 0.5) * DAY_S)
            };
            let row = |name: &'static str, date: Date, put: fn(Date, [Date; 2]) -> [Date; 2]| {
                let acts = [-1.0, 1.0].map(|days| {
                    let next = moved(date, days);
                    turn(SavePart::Dates(put(next, [first, last])))
                });
                let shown = dated(date.begins_s().unwrap_or_default());
                Row::stepped(name, shown, acts)
            };
            rows.push(row("From", first, |date, [_, last]| [date, last.max(date)]));
            rows.push(row("To", last, |date, [first, _]| [first.min(date), date]));
        }
        _ => {}
    }
    let ok = Command::Log(LogCommand::Track(TrackCommand::Save(part(suite, chosen))));
    let tiles = vec![
        Tile::new("OK", Act::SendClose(ok)),
        Tile::new("Cancel", Act::Close),
    ];
    let body = super::super::footer(ui, area, tiles);
    forms::form(ui, view.state, ListId::Popup, body, &rows);
}
