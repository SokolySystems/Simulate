//! The flight log, and the map of a flight in it.

use sim_glass::{ButtonLook, GlassError, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::flights::Flight;

use super::super::super::View;
use super::super::super::act::{Act, ListId, Popup, Tool};
use super::super::super::detail::Shows;
use super::super::super::fields::{day, time_of_day};
use super::super::super::forms::{self, Row};
use super::super::super::page::{
    Framing, flown, ground, looking_at, scale, small_map, zoom_buttons,
};
use super::super::super::painter::Painter;
use super::super::super::state::{BARS, RANGES_NM, Sight, State};
use super::super::super::style::{bold, distance, plain};

/// Height of the lines beneath the map.
const FACTS: f32 = 100.0;
/// The nearest a flight is looked at from when its window opens, nautical miles.
const NEAREST_NM: f64 = 2.0;
/// How much further than the flight the map shows.
const MARGIN: f64 = 1.15;

/// How long a flight lasted, in tenths of an hour or in hours and minutes.
fn hours(suite: &Suite, seconds: f64) -> String {
    if suite.logs.flights.hours_and_minutes {
        let minutes = (seconds / 60.0).floor() as u64;
        format!("{}:{:02}", minutes / 60, minutes % 60)
    } else {
        format!("{:.1}", seconds / 3_600.0)
    }
}

/// The day it began on.
fn began(suite: &Suite, flight: &Flight) -> String {
    let began = flight.began_utc_s;
    began.map_or_else(|| "__-___-__".to_owned(), |utc| day(suite, utc))
}

/// A flight in one line, to choose it by.
pub(super) fn titled(suite: &Suite, flight: &Flight) -> String {
    format!("{}  {}", began(suite, flight), flight.route())
}

/// The flights, the one under way first.
pub(super) fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let log = &suite.logs.flights;
    let count = log.flights.len() + usize::from(log.current.is_some());
    if count == 0 {
        forms::nothing(ui, area, "No Flights");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        let Some(flight) = log.listed(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let y = cell.centre().y;
        let style = bold(14.0, Theme::WHITE);
        let day = began(suite, flight);
        ui.canvas.text(pt(cell.x + 12.0, y), style.left(), &day);
        let route = flight.route();
        ui.canvas.text(pt(cell.x + 140.0, y), style.left(), &route);
        let lasted = hours(suite, flight.lasted_s);
        ui.canvas.runs(
            pt(cell.right() - 12.0, y),
            sim_glass::Align::Right,
            &[(style, &lasted), (style.sized(10.0), " Hours")],
        );
        ui.hit(cell, Act::Open(Popup::Tool(Tool::FlightMap(index, 0))));
    });
}

/// The menu of the list.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let log = &view.suite.logs.flights;
    let send = |command| Command::Log(command);
    let minutes = !log.hours_and_minutes;
    let shown = if minutes {
        "Show Hours and Minutes"
    } else {
        "Show Tenths of Hours"
    };
    let mut rows = vec![Row::Button(
        shown.to_owned(),
        Act::SendClose(send(LogCommand::HoursAndMinutes(minutes))),
    )];
    if log.listed(0).is_some() {
        let delete = Act::Send(send(LogCommand::DeleteFlights));
        let sure = Popup::asking("Delete all flights?", delete);
        rows.push(Row::Button("Delete All".to_owned(), Act::Instead(sure)));
    }
    rows
}

/// The menu of the map of flight `index`.
pub(super) fn map_menu(view: &View<'_>, index: usize) -> Vec<Row> {
    let Some(flight) = view.suite.logs.flights.listed(index) else {
        return Vec::new();
    };
    let delete = Command::Log(LogCommand::DeleteFlight(index));
    let gone = Act::All(vec![Act::Send(delete), Act::Close]);
    let question = format!("Delete the flight {}?", titled(view.suite, flight));
    vec![Row::Button(
        "Delete Flight".to_owned(),
        Act::Instead(Popup::asking(question, gone)),
    )]
}

/// The window of a flight that is open, with what lies over it.
fn open_map(state: &State) -> Option<(usize, i32, &[Popup])> {
    let popups = state.popups.as_slice();
    let place = popups
        .iter()
        .rposition(|popup| matches!(popup, Popup::Tool(Tool::FlightMap(..))))?;
    let (Some(Popup::Tool(Tool::FlightMap(index, steps))), over) =
        (popups.get(place), popups.get(place + 1..)?)
    else {
        return None;
    };
    Some((*index, *steps, over))
}

/// The middle of a flight, and a range that shows the whole of it, `steps` nearer.
fn look(flight: &Flight, steps: i32) -> Option<Sight> {
    let ends = |get: fn(LatLon) -> f64| {
        let places = flight.path.points().map(|point| get(point.at));
        places.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], v| {
            [low.min(v), high.max(v)]
        })
    };
    let [south, north] = ends(|at| at.lat_deg);
    let [west, east] = ends(|at| at.lon_deg);
    let centre = LatLon::new((south + north) / 2.0, (west + east) / 2.0);
    if !centre.is_on_earth() {
        return None;
    }
    let far = centre.distance_nm(LatLon::new(north, east)) * MARGIN;
    let shows = |scale: &f64| scale * BARS >= far.max(NEAREST_NM);
    let last = RANGES_NM.len() - 1;
    let fits = RANGES_NM.iter().position(shows).unwrap_or(last);
    let index = (fits as i32 - steps).clamp(0, last as i32) as usize;
    let scale_nm = RANGES_NM.get(index).copied()?;
    Some(Sight {
        centre,
        reach_nm: scale_nm * BARS,
        scale_nm,
    })
}

/// What the map of an open flight looks at.
pub(crate) fn flight_look(state: &State, suite: &Suite) -> Option<Sight> {
    let (index, steps, _) = open_map(state)?;
    look(suite.logs.flights.listed(index)?, steps)
}

/// Draws the map of a flight in the place of the page, if one is open. Returns the windows
/// over it.
pub(crate) fn draw_flight_map<'v>(
    p: &mut Painter<'_>,
    view: &View<'v>,
    area: Rect,
) -> Result<Option<&'v [Popup]>, GlassError> {
    let Some((index, steps, over)) = open_map(view.state) else {
        return Ok(None);
    };
    let suite = view.suite;
    let flight = suite.logs.flights.listed(index);
    let (head, rest) = area.split_top(36.0);
    let (chart, facts) = rest.split_bottom(FACTS);
    let seen = flight.and_then(|flight| look(flight, steps));
    let map = seen.map(|sight| {
        let framing = Framing {
            rect: chart,
            range_nm: sight.reach_nm,
            ahead: false,
        };
        looking_at(sight.centre, 0.0, framing)
    });
    if let Some(map) = map {
        p.map(ground(view, "page", map));
    }
    p.scene(|ui| {
        ui.hit(area, Act::Nothing);
        ui.canvas.fill(head, Theme::WINDOW);
        ui.lines(head, "Flight Log", bold(15.0, Theme::WHITE));
        ui.canvas.fill(facts, Theme::WINDOW);
        if map.is_none() {
            ui.canvas.fill(chart, Theme::BLACK);
        }
        let Some(flight) = flight else {
            forms::nothing(ui, chart, "No such flight");
            return;
        };
        if let Some(map) = map {
            ui.clip(chart, |ui| small_map(ui.canvas, view, &map));
            let zoom = |by: i32| {
                let steps = steps.saturating_add(by).clamp(-20, 20);
                Act::Instead(Popup::Tool(Tool::FlightMap(index, steps)))
            };
            zoom_buttons(ui, chart, [zoom(1), zoom(-1)]);
            scale(ui, &map, Shows::on(view, &map).ground());
        }
        told(ui, suite, flight, facts.inset(8.0));
    })?;
    if let Some((flight, map)) = flight.zip(map) {
        p.scene(|ui| ui.clip(chart, |ui| flown::flight(ui.canvas, &map, &flight.path)))?;
    }
    Ok(Some(over))
}

/// The lines beneath the map.
fn told(ui: &mut Ui<'_, '_, Act>, suite: &Suite, flight: &Flight, area: Rect) {
    let clock = |utc: Option<f64>| {
        utc.map_or_else(|| "__:__".to_owned(), |utc| time_of_day(suite, utc).text)
    };
    let to = if flight.to.is_empty() {
        "Current Flight"
    } else {
        &flight.to
    };
    let times = format!(
        "{} - {}",
        clock(flight.began_utc_s),
        clock(flight.ended_utc_s)
    );
    let left = [
        ("Date", began(suite, flight)),
        ("From", flight.from.clone()),
        ("Hours", hours(suite, flight.lasted_s)),
        ("Distance", format!("{} NM", distance(flight.distance_nm))),
    ];
    let right = [("", times), ("To", to.to_owned())];
    let columns = [
        (area.x, 78.0, &left[..]),
        (area.centre().x, 34.0, &right[..]),
    ];
    for (x, tab, lines) in columns {
        for (row, (name, value)) in (0_u8..).zip(lines) {
            let y = area.y + 10.0 + f32::from(row) * 21.0;
            let name_style = plain(12.0, Theme::LABEL).left();
            ui.canvas.text(pt(x, y), name_style, name);
            let value_style = bold(13.0, Theme::WHITE).left();
            ui.canvas.text(pt(x + tab, y), value_style, value);
        }
    }
}
