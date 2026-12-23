//! Finding a frequency: used lately, of what is near, on the plan, or the crew's own.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::navdata::{Airport, PointKind};
use sim3x_avionics::suite::radios::{Band, written};

use super::super::super::View;
use super::super::super::act::{Act, Entry, ListId, PointFor, Popup, RadioWindow, Tabs};
use super::super::super::forms::{self, Tile};
use super::super::super::pad::radio_name;
use super::super::super::style::{bold, plain};

/// Whether `khz` is of the navigation band.
pub(super) const fn is_nav(khz: u32) -> bool {
    khz < 118_000
}

/// Something with a frequency, or with several of them to choose from.
enum Row {
    Station(String, u32),
    /// An airport by its identifier.
    Several(String, String),
}

/// The band of a radio.
pub(super) const fn band(id: TunerId) -> Band {
    match id {
        TunerId::Com(_) => Band::Com,
        TunerId::Nav(_) => Band::Nav,
    }
}

/// The frequencies used lately, near, on the plan, and the crew's own.
pub(in crate::unit::popup) fn find(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    window: Rect,
    id: TunerId,
) {
    let com = matches!(id, TunerId::Com(_));
    let title = format!("Find {} Frequency", radio_name(id));
    let inside = ui.window(window, &title, Some(Act::Nothing));
    let near = if com {
        "Nearest Airports"
    } else {
        "Nearest Navaids"
    };
    let names = ["Recent", near, "Flight Plan", "User"];
    let body = forms::tabs(ui, view.state, inside, Tabs::Find, &names);
    let tab = view.state.tab(Tabs::Find);
    let mut tiles = vec![Tile::new("Back", Act::Close)];
    let edit = Act::Open(Popup::Radio(RadioWindow::Own(id)));
    let airport = Act::Enter(Entry::Point(PointFor::Tune(id)));
    if tab == 3 {
        tiles.push(Tile::new("Edit User\nFrequencies", edit));
    } else if com {
        tiles.push(Tile::new("Select an\nAirport", airport));
    }
    let body = super::super::footer(ui, body, tiles);
    let rows = match tab {
        0 => recent(view, id),
        1 if com => airports(view),
        1 => navaids(view),
        2 => planned(view, com),
        _ => own(view, id),
    };
    list(ui, view, body, id, &rows);
}

/// The frequencies of one airport.
pub(super) fn airport(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    window: Rect,
    id: TunerId,
    ident: &str,
) {
    let inside = ui.window(window, "Select Frequency", Some(Act::Nothing));
    let body = super::super::footer(ui, inside, vec![Tile::new("Back", Act::Close)]);
    let mut rows = Vec::new();
    if let Some(airport) = view.db.airport(ident) {
        rows.extend(of_airport(&airport, band(id)).map(|(name, khz)| Row::Station(name, khz)));
    }
    list(ui, view, body, id, &rows);
}

fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, body: Rect, id: TunerId, rows: &[Row]) {
    if rows.is_empty() {
        forms::nothing(ui, body, "No Frequencies");
        return;
    }
    let place = (ListId::Popup, body, 46.0);
    forms::list(ui, view.state, place, rows.len(), |ui, index, cell| {
        let cell = cell.inset(2.0);
        match rows.get(index) {
            Some(Row::Station(name, khz)) => {
                let tune = Command::Radio(RadioCommand::Standby(id, *khz));
                let act = Act::All(vec![Act::Send(tune), Act::CloseAll]);
                frequency(ui, cell, name, *khz, act);
            }
            Some(Row::Several(ident, name)) => {
                let window = RadioWindow::Airport(id, ident.clone());
                let act = Act::Open(Popup::Radio(window));
                row(ui, cell, name, "Select Frequency...", act);
            }
            None => {}
        }
    });
}

/// A row with a name at its left and `value` in cyan at its right.
fn row(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, value: &str, act: Act) {
    ui.button_body(cell, ButtonLook::default());
    lettered(ui, cell, name, value);
    ui.hit(cell, act);
}

fn lettered(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, value: &str) {
    let y = cell.centre().y;
    let cyan = bold(14.0, Theme::CYAN);
    let wide = ui.canvas.width(cyan, value);
    let style = plain(12.5, Theme::WHITE).left();
    let room = cell.w - wide - 30.0;
    ui.canvas
        .text_within(pt(cell.x + 10.0, y), style, room, name);
    ui.canvas
        .runs(pt(cell.right() - 10.0, y), Align::Right, &[(cyan, value)]);
}

fn read(khz: u32) -> String {
    written(khz, if is_nav(khz) { Band::Nav } else { Band::Com })
}

/// A row with a station and its frequency.
pub(crate) fn frequency(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, khz: u32, act: Act) {
    row(ui, cell, name, &read(khz), act);
}

/// A station and its frequency, only to be read.
pub(super) fn station(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, khz: u32) {
    ui.canvas.fill(cell, Theme::PANEL);
    ui.canvas.frame(cell, 1.5, Theme::RULE);
    lettered(ui, cell, name, &read(khz));
}

fn of_airport(airport: &Airport, band: Band) -> impl Iterator<Item = (String, u32)> {
    let tuned = airport
        .frequencies
        .iter()
        .filter(move |f| band.tunes(f.khz));
    tuned.map(|f| (format!("{}  {}", airport.point.ident, f.service), f.khz))
}

/// An airport as a row: its one frequency, or the way to all of them.
fn as_row(airport: &Airport, band: Band) -> Option<Row> {
    let mut stations = of_airport(airport, band);
    let (name, khz) = stations.next()?;
    if stations.next().is_none() {
        return Some(Row::Station(name, khz));
    }
    let point = &airport.point;
    Some(Row::Several(
        point.ident.clone(),
        format!("{}  {}", point.ident, point.name),
    ))
}

fn airports(view: &View<'_>) -> Vec<Row> {
    let near = view.cache.airports.iter();
    near.filter_map(|airport| as_row(airport, Band::Com))
        .collect()
}

fn navaids(view: &View<'_>) -> Vec<Row> {
    let localizers = view.cache.airports.iter();
    let mut rows: Vec<Row> = localizers
        .flat_map(|airport| of_airport(airport, Band::Nav))
        .map(|(name, khz)| Row::Station(name, khz))
        .collect();
    if let Some(fix) = view.suite.sensed.gps {
        let vors = view.db.nearest(PointKind::Vor, fix.at, 15);
        rows.extend(vors.into_iter().filter_map(|vor| {
            let khz = vor.khz?;
            Some(Row::Station(format!("{}  {}", vor.ident, vor.name), khz))
        }));
    }
    rows
}

fn planned(view: &View<'_>, com: bool) -> Vec<Row> {
    let band = if com { Band::Com } else { Band::Nav };
    let mut rows = Vec::new();
    for point in &view.suite.fms.plan.points {
        let point = &point.point;
        if point.kind == PointKind::Airport {
            let airport = view.db.airport(&point.ident);
            rows.extend(airport.and_then(|airport| as_row(&airport, band)));
        } else if let (false, Some(khz)) = (com, point.khz) {
            let name = format!("{}  {}", point.ident, point.name);
            rows.push(Row::Station(name, khz));
        }
    }
    rows
}

fn recent(view: &View<'_>, id: TunerId) -> Vec<Row> {
    let used = view.suite.radios.tuner(id);
    let used = used.map_or(&[][..], |tuner| &tuner.recent_khz);
    let named = |khz: &u32| {
        let name = view.cache.stations.get(khz).cloned();
        Row::Station(name.unwrap_or_default(), *khz)
    };
    used.iter().map(named).collect()
}

/// The crew's own frequencies, once they have one.
fn own(view: &View<'_>, id: TunerId) -> Vec<Row> {
    let kept = view.suite.radios.user.iter();
    kept.filter(|one| one.band == band(id))
        .filter_map(|one| Some(Row::Station(one.name.clone(), one.khz?)))
        .collect()
}
