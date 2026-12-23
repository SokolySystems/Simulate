//! Stored plans and waypoints, logs, weight and balance, databases, checklists and lean
//! assist.

use sim_glass::{Align, ButtonLook, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::command::{CheckCommand, Command};
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::load::Balance;
use sim3x_avionics::suite::timers::TimerCommand;

use super::super::View;
use super::super::act::{Act, Entry, ListId, NumberFor, PointFor, Popup, TextFor, Tool};
use super::super::fields::{enroute, time_of_day};
use super::super::forms::{self, Row, Tile};
use super::super::style::{bold, distance, plain};
use super::find;

/// Pounds in a kilogram.
const LB_PER_KG: f64 = 2.204_622_6;

/// Draws a tool.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, tool: Tool) {
    let (title, tiles) = match tool {
        Tool::StoredPlans => ("Flight Plan List", stored_buttons(view)),
        Tool::UserPoints => ("User Waypoints", user_buttons(view)),
        Tool::TrackLog => ("Track Log", track_buttons(view)),
        Tool::FlightLog => ("Flight Log", Vec::new()),
        Tool::WeightBalance => ("Weight & Balance", Vec::new()),
        Tool::Databases => ("Databases", Vec::new()),
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let body = super::footer(ui, inside, tiles);
    match tool {
        Tool::StoredPlans => stored(ui, view, body),
        Tool::UserPoints => user_points(ui, view, body),
        Tool::TrackLog => track(ui, view, body),
        Tool::FlightLog => flights(ui, view, body),
        Tool::WeightBalance => weight(ui, view, body),
        Tool::Databases => databases(ui, view, body),
    }
}

fn stored_buttons(view: &View<'_>) -> Vec<Tile> {
    let save = Act::Send(Command::Plan(PlanCommand::Store(None)));
    let has = !view.suite.fms.plan.points.is_empty();
    vec![Tile::new("Save Copy of Active Plan", save).enabled(has)]
}

fn stored(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let plans = &view.suite.fms.stored;
    if plans.is_empty() {
        forms::nothing(ui, area, "No Flight Plans");
        return;
    }
    let place = (ListId::Popup, area, 56.0);
    forms::list(ui, view.state, place, plans.len(), |ui, index, cell| {
        let Some(plan) = plans.get(index) else { return };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let left = cell.x + 12.0;
        let title = bold(13.5, Theme::CYAN).left();
        ui.canvas
            .text_within(pt(left, cell.y + 17.0), title, cell.w - 24.0, &plan.title());
        let line = format!(
            "{} waypoints   {} NM",
            plan.points.len(),
            distance(plan.length_nm())
        );
        ui.canvas.text(
            pt(left, cell.y + 38.0),
            plain(11.0, Theme::WHITE).left(),
            &line,
        );
        let send = |command| Act::Send(Command::Plan(command));
        let sure = |question: &str, command| {
            Act::Open(Popup::Confirm {
                question: question.to_owned(),
                act: Box::new(send(command)),
            })
        };
        let options = vec![
            (
                "Activate".to_owned(),
                sure("Activate this flight plan?", PlanCommand::Recall(index)),
            ),
            (
                "Rename".to_owned(),
                Act::Enter(Entry::Text(TextFor::PlanName(index))),
            ),
            (
                "Delete".to_owned(),
                sure("Delete this flight plan?", PlanCommand::DeleteStored(index)),
            ),
        ];
        ui.hit(cell, super::options::chooser(&plan.title(), options));
    });
}

fn user_buttons(view: &View<'_>) -> Vec<Tile> {
    let fix = view.suite.sensed.gps;
    let mark = fix.map_or(Act::Nothing, |fix| mark_here(view, fix.at));
    vec![Tile::new("Mark Present Position", mark).enabled(fix.is_some())]
}

/// Stores a waypoint at a place under the next free name.
pub(crate) fn mark_here(view: &View<'_>, at: sim3x_avionics::earth::LatLon) -> Act {
    let taken = &view.suite.fms.user_points;
    let free = (1..1_000_u16)
        .map(|number| format!("USR{number:03}"))
        .find(|name| !taken.iter().any(|point| point.ident == *name));
    let point = sim3x_avionics::navdata::NavPoint {
        ident: free.unwrap_or_else(|| "USR".to_owned()),
        name: "User waypoint".to_owned(),
        region: String::new(),
        kind: sim3x_avionics::navdata::PointKind::User,
        at,
        elevation_ft: view.db.terrain_ft(at),
        khz: None,
        longest_runway_ft: None,
        towered: false,
    };
    Act::Send(Command::Plan(PlanCommand::StoreUser(Box::new(point))))
}

fn user_points(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let points = &view.suite.fms.user_points;
    if points.is_empty() {
        forms::nothing(ui, area, "No User Waypoints");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        let Some(point) = points.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        find::row(ui, view, cell, point);
        let ident = point.ident.clone();
        let look = |what| Act::Take(what, Box::new(point.clone()));
        let rename = TextFor::UserName(ident.clone().into_boxed_str());
        let delete = Command::Plan(PlanCommand::DeleteUser(ident.clone()));
        let options = vec![
            ("Direct-To".to_owned(), look(PointFor::Direct)),
            ("Show".to_owned(), look(PointFor::Look)),
            ("Rename".to_owned(), Act::Enter(Entry::Text(rename))),
            ("Delete".to_owned(), Act::SendClose(delete)),
        ];
        ui.hit(cell, super::options::chooser(&ident, options));
    });
}

fn track_buttons(view: &View<'_>) -> Vec<Tile> {
    let recording = view.suite.timers.recording;
    let send = |command| Act::Send(Command::Timer(command));
    vec![
        Tile::new("Record", send(TimerCommand::RecordTrack(!recording))).lamp(recording),
        Tile::new("Clear", send(TimerCommand::ClearTrack))
            .enabled(!view.suite.timers.track.is_empty()),
    ]
}

fn track(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let track = &view.suite.timers.track;
    let length: f64 = track
        .iter()
        .zip(track.iter().skip(1))
        .map(|(a, b)| a.distance_nm(*b))
        .sum();
    let rows = [
        Row::Fact("Points".to_owned(), track.len().to_string()),
        Row::Fact("Distance".to_owned(), format!("{} NM", distance(length))),
        Row::Fact(
            "Top Speed".to_owned(),
            format!("{:.0} KT", view.suite.timers.top_speed_kt),
        ),
    ];
    forms::form(ui, view.state, ListId::Popup, area, &rows);
}

fn flights(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let timers = &view.suite.timers;
    if timers.flights.is_empty() {
        forms::nothing(ui, area, "No Flights");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    let flights = &timers.flights;
    forms::list(ui, view.state, place, flights.len(), |ui, index, cell| {
        let Some(flight) = flights.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let began = flight.began_utc_s.map_or_else(
            || "--:--".to_owned(),
            |utc| time_of_day(view.suite, utc).text,
        );
        let y = cell.centre().y;
        let route = format!("{began}   {} - {}", flight.from, flight.to);
        ui.canvas.text(
            pt(cell.x + 12.0, y),
            bold(13.0, Theme::WHITE).left(),
            &route,
        );
        let line = format!(
            "{}   {} NM",
            enroute(flight.lasted_s),
            distance(flight.distance_nm)
        );
        ui.canvas.text(
            pt(cell.right() - 12.0, y),
            bold(12.0, Theme::CYAN).right(),
            &line,
        );
        let delete = Command::Timer(TimerCommand::DeleteFlight(index));
        let act = Act::Open(Popup::Confirm {
            question: format!("Delete {} - {} from the log?", flight.from, flight.to),
            act: Box::new(Act::Send(delete)),
        });
        ui.hit(cell, act);
    });
}

fn weight(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let metric = suite.settings.units.kilograms;
    let (scale, unit) = if metric {
        (1.0 / LB_PER_KG, "KG")
    } else {
        (1.0, "LB")
    };
    let layout = &suite.aircraft.mass;
    let weighed = |lb: f64| format!("{:.0} {unit}", lb * scale);
    let fuel = suite.engine.fuel_remaining_gal;
    let mut rows = vec![Row::Fact("Empty".to_owned(), weighed(layout.empty_lb))];
    for (index, station) in layout.stations.iter().enumerate() {
        if station.kind == sim3x_avionics::aircraft::StationKind::Fuel {
            let fuel_lb = fuel * suite.aircraft.fuel_lb_per_gal;
            rows.push(Row::Fact(station.name.clone(), weighed(fuel_lb)));
            continue;
        }
        let lb = suite.load.stations_lb.get(index).copied().unwrap_or(0.0);
        let entry = Entry::Number(NumberFor::Station(index));
        rows.push(Row::typed(&station.name, weighed(lb), entry));
    }
    let burn = format!("{:.1} GAL", suite.load.burn_gal);
    rows.push(Row::typed(
        "Fuel Burn",
        burn,
        Entry::Number(NumberFor::Burn),
    ));
    let (form, chart) = area.split_top(area.h * 0.5);
    forms::form(ui, view.state, ListId::Popup, form, &rows);
    let loading = suite.load.balance(&suite.aircraft, fuel);
    let named = [
        ("Zero Fuel", loading.zero_fuel, Theme::WHITE),
        ("Now", loading.now, Theme::GREEN),
        ("Landing", loading.landing, Theme::CYAN),
    ];
    envelope(ui, view, chart.inset(6.0), &named);
}

/// The envelope with the balances in it, red where one lies outside.
fn envelope(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    area: Rect,
    balances: &[(&str, Balance, Rgba8)],
) {
    let layout = &view.suite.aircraft.mass;
    let (chart, words) = area.split_left(area.w * 0.56);
    let ends = |axis: fn(&[f64; 2]) -> f64| {
        let values = || layout.envelope.iter().map(axis);
        let low = values().fold(f64::INFINITY, f64::min);
        let high = values().fold(f64::NEG_INFINITY, f64::max);
        let spare = (high - low) * 0.12;
        [low - spare, high + spare]
    };
    let ([x0, x1], [y0, y1]) = (ends(|p| p[0]), ends(|p| p[1]));
    let place = |arm: f64, weight: f64| {
        pt(
            chart.x + chart.w * ((arm - x0) / (x1 - x0)).clamp(0.0, 1.0) as f32,
            chart.bottom() - chart.h * ((weight - y0) / (y1 - y0)).clamp(0.0, 1.0) as f32,
        )
    };
    ui.canvas.frame(chart, 1.5, Theme::RULE);
    let corners: Vec<_> = layout
        .envelope
        .iter()
        .map(|[arm, weight]| place(*arm, *weight))
        .collect();
    ui.canvas.outline(&corners, 2.0, Theme::GREEN);
    for (index, (name, balance, colour)) in balances.iter().enumerate() {
        let allowed = layout.allows(*balance);
        let shown = if allowed { *colour } else { Theme::RED };
        ui.canvas
            .disc(place(balance.arm_in, balance.weight_lb), 5.0, shown);
        let y = words.y + 18.0 + index as f32 * 48.0;
        let x = words.x + 16.0;
        ui.canvas.text(pt(x, y), bold(12.0, shown).left(), name);
        let text = format!("{:.0} LB  {:.1} IN", balance.weight_lb, balance.arm_in);
        ui.canvas
            .text(pt(x, y + 18.0), plain(11.5, Theme::WHITE).left(), &text);
    }
    if balances.iter().any(|(_, b, _)| !layout.allows(*b)) {
        let at = pt(words.centre().x, words.bottom() - 12.0);
        ui.canvas.text(at, bold(12.0, Theme::RED), "OUTSIDE LIMITS");
    }
}

/// The editions of the databases aboard.
pub(crate) fn databases(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let editions = view.db.editions();
    if editions.is_empty() {
        forms::nothing(ui, area, "No databases found");
        return;
    }
    for (index, edition) in editions.iter().take(9).enumerate() {
        let y = area.y + 22.0 + index as f32 * 38.0;
        ui.canvas.text_within(
            pt(area.x + 8.0, y),
            bold(12.0, Theme::WHITE).left(),
            area.w * 0.42,
            &edition.coverage,
        );
        ui.canvas.text(
            pt(area.x + area.w * 0.52, y),
            plain(12.0, Theme::CYAN),
            &edition.cycle,
        );
        let dates = format!("{} - {}", edition.effective, edition.expires);
        ui.canvas.runs(
            pt(area.right() - 8.0, y),
            Align::Right,
            &[(plain(11.5, Theme::WHITE), &dates)],
        );
    }
}

/// A checklist: pressing an item ticks it.
pub(super) fn checklist(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let suite = view.suite;
    let Some(list) = suite.aircraft.checklists.get(index) else {
        let inside = ui.window(window, "Checklist", Some(Act::Nothing));
        forms::nothing(ui, inside, "No such checklist");
        return;
    };
    let inside = ui.window(window, &list.title, Some(Act::Nothing));
    let ticks = suite.checked.get(index);
    let done = |item: usize| {
        ticks
            .and_then(|ticks| ticks.get(item))
            .copied()
            .unwrap_or(false)
    };
    let send = |command| Act::Send(Command::Check(command));
    let next = index.wrapping_add(1);
    let more = next < suite.aircraft.checklists.len();
    let tiles = vec![
        Tile::new("Reset", send(CheckCommand::ResetList(index))),
        Tile::new("Next\nChecklist", Act::Instead(Popup::Checklist(next))).enabled(more),
    ];
    let body = super::footer(ui, inside, tiles);
    let place = (ListId::Popup, body, 46.0);
    forms::list(ui, view.state, place, list.items.len(), |ui, item, cell| {
        let Some(check) = list.items.get(item) else {
            return;
        };
        let cell = cell.inset(2.0);
        let ticked = done(item);
        ui.button_body(cell, ButtonLook::default());
        let square = Rect::centred(pt(cell.x + 22.0, cell.centre().y), 22.0, 22.0);
        ui.canvas.frame(square, 2.0, Theme::WHITE);
        if ticked {
            let tick = [
                pt(square.x + 4.0, square.y + 11.0),
                pt(square.x + 9.0, square.y + 17.0),
                pt(square.x + 18.0, square.y + 4.0),
            ];
            ui.canvas.path(&tick, 3.0, Theme::GREEN);
        }
        let colour = if ticked { Theme::GREEN } else { Theme::WHITE };
        let y = cell.centre().y;
        ui.canvas.text_within(
            pt(cell.x + 44.0, y),
            plain(12.5, colour).left(),
            cell.w * 0.46,
            &check.challenge,
        );
        ui.canvas.text_within(
            pt(cell.right() - 10.0, y),
            bold(11.5, colour).right(),
            cell.w * 0.42,
            &check.response,
        );
        ui.hit(cell, send(CheckCommand::Item(index, item, !ticked)));
    });
}

/// Lean assist: the exhaust temperatures and which cylinder peaked.
pub(super) fn lean(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Lean Assist", Some(Act::Nothing));
    let engine = &view.suite.engine;
    let on = engine.lean.is_some();
    let act = Act::Send(Command::Engine(EngineCommand::LeanAssist(!on)));
    let body = super::footer(ui, inside, vec![Tile::new("Lean Assist", act).lamp(on)]);
    super::super::page::cylinders(ui, view, Rect::new(body.x, body.y, body.w, 320.0));
    let Some(lean) = engine.lean else {
        let foot = pt(body.centre().x, body.bottom() - 60.0);
        ui.canvas
            .text(foot, plain(13.0, Theme::LABEL), "Turn on, then lean slowly");
        return;
    };
    let peak = lean.first.map_or_else(
        || "No cylinder has peaked".to_owned(),
        |first| format!("Cylinder {} peaked first", first + 1),
    );
    let flow = lean
        .flow_at_peak_gph
        .map_or_else(String::new, |gph| format!("Fuel flow at peak {gph:.1} GPH"));
    for (index, line) in (0_u8..).zip([peak, flow]) {
        let at = pt(
            body.centre().x,
            body.bottom() - 80.0 + f32::from(index) * 26.0,
        );
        ui.canvas.text(at, bold(13.0, Theme::CYAN), &line);
    }
}
