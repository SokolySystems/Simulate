//! How the map is set up.

mod traffic;
mod weather;

use sim_glass::{Rect, Ui};

use sim3x_avionics::command::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::{MapOrientation, MapSetup, Shown};

use super::super::View;
use super::super::act::{Act, ListId, Tabs};
use super::super::forms::{self, Row};
use super::super::state::RANGES_NM;
use super::chart_frame::scale_text;
use super::map::{changed, layer};

/// The setup window's inside.
pub(crate) fn map_setup(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, inside: Rect) {
    let names = [
        "General", "Map", "Line", "Points", "Airspace", "Weather", "Traffic",
    ];
    let body = forms::tabs(ui, view.state, inside, Tabs::MapSetup, &names);
    let setup = view.suite.settings.map;
    let rows = match view.state.tab(Tabs::MapSetup) {
        0 => general(setup),
        1 => ground(setup),
        2 => lines(setup),
        3 => points(setup),
        4 => vec![layer(setup, "Airspace", |l| &mut l.airspace)],
        5 => weather::rows(view),
        _ => traffic::rows(view),
    };
    forms::form(ui, view.state, ListId::Popup, body, &rows);
}

/// A choice among values of the map's setup.
fn choice<T: Copy + PartialEq>(
    setup: MapSetup,
    name: &str,
    now: T,
    values: &[(String, T)],
    put: impl Fn(&mut MapSetup, T),
) -> Row {
    let chosen = values.iter().position(|(_, value)| *value == now);
    let options = values
        .iter()
        .map(|(label, value)| {
            let mut changed = setup;
            put(&mut changed, *value);
            let act = Act::SendClose(Command::Set(Setting::Map(changed)));
            (label.clone(), act)
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}

/// The ranges up to which something is shown: `words` first, then ranges of the map.
fn shown(
    setup: MapSetup,
    name: &str,
    now: Shown,
    words: &[(&str, Shown)],
    put: impl Fn(&mut MapSetup, Shown),
) -> Row {
    let named = words
        .iter()
        .map(|(word, value)| ((*word).to_owned(), *value));
    let ranges = RANGES_NM.iter().filter(|nm| (2.0..=500.0).contains(*nm));
    let ranges = ranges.map(|nm| (range_name(*nm), Shown::UpTo(*nm)));
    let values: Vec<(String, Shown)> = named.chain(ranges).collect();
    choice(setup, name, now, &values, put)
}

/// A range as the scale bar carries it.
fn range_name(nm: f64) -> String {
    let (number, unit) = scale_text(nm);
    format!("{number} {unit}")
}

fn general(setup: MapSetup) -> Vec<Row> {
    let orientations = [
        ("North Up", MapOrientation::NorthUp),
        ("Track Up", MapOrientation::TrackUp),
        ("DTK Up", MapOrientation::CourseUp),
    ]
    .map(|(name, value)| (name.to_owned(), value));
    let above: Vec<(String, Option<f64>)> = std::iter::once(("Off".to_owned(), None))
        .chain(RANGES_NM.iter().map(|nm| (range_name(*nm), Some(*nm))))
        .collect();
    vec![
        choice(
            setup,
            "Orientation",
            setup.orientation,
            &orientations,
            |s, v| s.orientation = v,
        ),
        choice(
            setup,
            "North Up Above",
            setup.north_up_above_nm,
            &above,
            |s, v| s.north_up_above_nm = v,
        ),
        Row::switch(
            "North Up On Ground",
            setup.north_up_on_ground,
            changed(setup, |s| s.north_up_on_ground = !s.north_up_on_ground),
        ),
        Row::switch(
            "Auto Zoom",
            setup.auto_zoom,
            changed(setup, |s| s.auto_zoom = !s.auto_zoom),
        ),
        Row::switch(
            "Compass Arc",
            setup.compass_arc,
            changed(setup, |s| s.compass_arc = !s.compass_arc),
        ),
        Row::switch(
            "Flight Plan Info",
            setup.plan_info,
            changed(setup, |s| s.plan_info = !s.plan_info),
        ),
        Row::switch(
            "Wind Vector",
            setup.wind_arrow,
            changed(setup, |s| s.wind_arrow = !s.wind_arrow),
        ),
    ]
}

fn ground(setup: MapSetup) -> Vec<Row> {
    let reserves: Vec<(String, Option<u16>)> = std::iter::once(("Off".to_owned(), None))
        .chain([15_u16, 30, 45, 60, 90, 120].map(|minutes| {
            let text = format!("{:02}:{:02}", minutes / 60, minutes % 60);
            (text, Some(minutes))
        }))
        .collect();
    vec![
        layer(setup, "Topo Shading", |l| &mut l.topography),
        layer(setup, "Terrain Shading", |l| &mut l.terrain),
        layer(setup, "Obstacles", |l| &mut l.obstacles),
        layer(setup, "Roads", |l| &mut l.roads),
        layer(setup, "Cities", |l| &mut l.cities),
        choice(
            setup,
            "Fuel Range (RSV)",
            setup.fuel_reserve_min,
            &reserves,
            |s, v| s.fuel_reserve_min = v,
        ),
        Row::switch(
            "Glide Range Ring",
            setup.glide_ring,
            changed(setup, |s| s.glide_ring = !s.glide_ring),
        ),
        Row::switch(
            "Sel Alt Intercept Arc",
            setup.altitude_arc,
            changed(setup, |s| s.altitude_arc = !s.altitude_arc),
        ),
    ]
}

fn lines(setup: MapSetup) -> Vec<Row> {
    let vectors = [
        ("Off", None),
        ("30 Seconds", Some(30)),
        ("60 Seconds", Some(60)),
        ("2 Minutes", Some(120)),
        ("5 Minutes", Some(300)),
        ("10 Minutes", Some(600)),
    ]
    .map(|(name, value)| (name.to_owned(), value));
    vec![
        choice(
            setup,
            "Track Vector",
            setup.track_vector_s,
            &vectors,
            |s, v| s.track_vector_s = v,
        ),
        Row::switch(
            "Track Log",
            setup.track_log,
            changed(setup, |s| s.track_log = !s.track_log),
        ),
        Row::switch(
            "Best Airport Line",
            setup.best_airport_line,
            changed(setup, |s| s.best_airport_line = !s.best_airport_line),
        ),
        Row::switch(
            "Runway Extensions",
            setup.runway_extensions,
            changed(setup, |s| s.runway_extensions = !s.runway_extensions),
        ),
    ]
}

fn points(setup: MapSetup) -> Vec<Row> {
    vec![
        layer(setup, "Airports", |l| &mut l.airports),
        layer(setup, "Navaids", |l| &mut l.navaids),
        layer(setup, "Intersections & VRP", |l| &mut l.fixes),
        layer(setup, "User Waypoints", |l| &mut l.user_points),
        layer(setup, "Airways", |l| &mut l.airways),
    ]
}
