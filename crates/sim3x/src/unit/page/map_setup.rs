//! How the map is set up.

mod misc;
mod track;
mod traffic;
mod weather;

use sim_glass::{Rect, Ui};

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::{
    Airways, DetailLevel, MapLayers, MapOrientation, MapSetup, MapType, Shown, TextSize, TrackSetup,
};

use super::super::View;
use super::super::act::{Act, ListId, Tabs};
use super::super::forms::{self, Row};
use super::super::state::RANGES_NM;
use super::chart_frame::scale_text;
use super::map::{changed, layer};

/// Minutes a press changes the fuel reserve by.
const RESERVE_STEP_MIN: i16 = 5;

/// A tab of the window: its name, what is on it, and how it goes back to the setup it was
/// made with, which is the second.
type Tab = (
    &'static str,
    fn(&View<'_>) -> Vec<Row>,
    fn(&mut MapSetup, &MapSetup),
);

/// The place of the tab of the lines.
const LINE: usize = 2;

const TABS: [Tab; 9] = [
    (
        "General",
        |view| general(view.suite.settings.map),
        |now, made| {
            *now = MapSetup {
                orientation: made.orientation,
                north_up_above_nm: made.north_up_above_nm,
                north_up_on_ground: made.north_up_on_ground,
                auto_zoom: made.auto_zoom,
                detail: made.detail,
                compass_arc: made.compass_arc,
                plan_info: made.plan_info,
                ..*now
            };
        },
    ),
    (
        "Map",
        |view| ground(view.suite.settings.map),
        |now, made| {
            now.map_type = made.map_type;
            now.fuel_range = made.fuel_range;
            now.fuel_reserve_min = made.fuel_reserve_min;
            now.glide_ring = made.glide_ring;
            now.altitude_arc = made.altitude_arc;
            now.layers = MapLayers {
                traffic: now.layers.traffic,
                weather: now.layers.weather,
                ..made.layers
            };
        },
    ),
    (
        "Line",
        |view| lines(view.suite),
        |now, made| {
            now.track_log = made.track_log;
            now.best_airport_line = made.best_airport_line;
        },
    ),
    (
        "Airport",
        |view| airports(view.suite.settings.map),
        |now, made| now.airports = made.airports,
    ),
    (
        "Navaid",
        |view| navaids(view.suite.settings.map),
        |now, made| now.navaids = made.navaids,
    ),
    (
        "Airspace",
        |view| airspaces(view.suite.settings.map),
        |now, made| now.airspaces = made.airspaces,
    ),
    ("Traffic", traffic::rows, |now, made| {
        now.traffic = made.traffic;
        now.layers.traffic = made.layers.traffic;
    }),
    ("Weather", weather::rows, |now, made| {
        now.weather = made.weather;
        now.layers.weather = made.layers.weather;
    }),
    (
        "Misc",
        |view| misc::rows(view.suite.settings.map),
        |now, made| {
            now.field_of_view = made.field_of_view;
        },
    ),
];

/// The setup window's inside.
pub(crate) fn map_setup(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, inside: Rect) {
    let names = TABS.map(|(name, ..)| name);
    let body = forms::tabs(ui, view.state, inside, Tabs::MapSetup, &names);
    let rows = TABS.get(view.state.tab(Tabs::MapSetup));
    let rows = rows.map_or_else(Vec::new, |(_, rows, _)| rows(view));
    forms::form(ui, view.state, ListId::Popup, body, &rows);
}

/// The menu of the window: what the tab in front sets goes back to what it was made with.
pub(crate) fn menu(view: &View<'_>) -> Vec<Row> {
    let tab = TABS.get(view.state.tab(Tabs::MapSetup));
    let restore = tab.map(|(_, _, restore)| {
        let restored = changed(view.suite.settings.map, |setup| {
            restore(setup, &MapSetup::default());
        });
        // The recording of the track belongs to the lines, and is no part of the map's setup.
        let line = view.state.tab(Tabs::MapSetup) == LINE;
        let track = line.then(|| Act::Send(Command::Set(Setting::Track(TrackSetup::default()))));
        let acts = [Act::Close, restored].into_iter().chain(track);
        let act = Act::All(acts.collect());
        Row::Button("Restore Category Defaults".to_owned(), act)
    });
    restore.into_iter().collect()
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

/// A choice among values with names that do not change.
fn named<T: Copy + PartialEq, const N: usize>(
    setup: MapSetup,
    name: &str,
    now: T,
    values: [(&str, T); N],
    put: impl Fn(&mut MapSetup, T),
) -> Row {
    let values = values.map(|(name, value)| (name.to_owned(), value));
    choice(setup, name, now, &values, put)
}

/// A switch of the map's setup.
fn switch(setup: MapSetup, name: &str, get: fn(&mut MapSetup) -> &mut bool) -> Row {
    let mut now = setup;
    let on = *get(&mut now);
    let act = changed(setup, |setup| {
        let switch = get(setup);
        *switch = !*switch;
    });
    Row::switch(name, on, act)
}

/// Up to what range a feature is shown.
fn shown(setup: MapSetup, name: &str, get: fn(&mut MapSetup) -> &mut Shown) -> Row {
    let fixed = [
        ("Off", Shown::Off),
        ("Auto", Shown::Auto),
        ("On", Shown::On),
    ];
    ranges(setup, name, &fixed, get)
}

fn ranges(
    setup: MapSetup,
    name: &str,
    fixed: &[(&str, Shown)],
    get: fn(&mut MapSetup) -> &mut Shown,
) -> Row {
    let fixed = fixed
        .iter()
        .map(|(name, shown)| ((*name).to_owned(), *shown));
    let ranges = Shown::RANGES_NM.map(|nm| (format!("{nm} NM"), Shown::UpTo(nm)));
    let values: Vec<(String, Shown)> = fixed.chain(ranges).collect();
    let mut now = setup;
    let now = *get(&mut now);
    choice(setup, name, now, &values, |setup, value| {
        *get(setup) = value;
    })
}

fn text_size(setup: MapSetup, get: fn(&mut MapSetup) -> &mut TextSize) -> Row {
    let sizes = [
        ("Small", TextSize::Small),
        ("Medium", TextSize::Medium),
        ("Large", TextSize::Large),
    ];
    let mut now = setup;
    let now = *get(&mut now);
    named(setup, "Text Size", now, sizes, |setup, size| {
        *get(setup) = size;
    })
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
    ];
    let levels = [
        ("Least", DetailLevel::Least),
        ("Less", DetailLevel::Less),
        ("Normal", DetailLevel::Normal),
        ("More", DetailLevel::More),
        ("Most", DetailLevel::Most),
    ];
    let above: Vec<(String, Option<f64>)> = std::iter::once(("Off".to_owned(), None))
        .chain(RANGES_NM.iter().map(|nm| (range_name(*nm), Some(*nm))))
        .collect();
    vec![
        named(
            setup,
            "Orientation",
            setup.orientation,
            orientations,
            |s, v| s.orientation = v,
        ),
        choice(
            setup,
            "North Up Above",
            setup.north_up_above_nm,
            &above,
            |s, v| s.north_up_above_nm = v,
        ),
        switch(setup, "North Up On Ground", |s| &mut s.north_up_on_ground),
        switch(setup, "Auto Zoom", |s| &mut s.auto_zoom),
        named(setup, "Detail Level", setup.detail, levels, |s, v| {
            s.detail = v;
        }),
        switch(setup, "Compass Arc", |s| &mut s.compass_arc),
        switch(setup, "Flight Plan Info", |s| &mut s.plan_info),
    ]
}

/// The fuel reserve in hours and minutes between the buttons that change it.
fn reserve(setup: MapSetup) -> Row {
    let minutes = setup.fuel_reserve_min;
    let step = |by: i16| changed(setup, |setup| setup.change_reserve(by));
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let buttons = vec![
        ("-".to_owned(), false, step(-RESERVE_STEP_MIN)),
        (time, false, Act::Nothing),
        ("+".to_owned(), false, step(RESERVE_STEP_MIN)),
    ];
    Row::Buttons("Fuel Reserve Time".to_owned(), buttons)
}

fn ground(setup: MapSetup) -> Vec<Row> {
    let types = [("VFR", MapType::Vfr), ("IFR", MapType::Ifr)];
    vec![
        named(setup, "Map Type", setup.map_type, types, |s, v| {
            s.map_type = v;
        }),
        layer(setup, "Topo Shading", |l| &mut l.topography),
        layer(setup, "Terrain Shading", |l| &mut l.terrain),
        layer(setup, "Obstacles", |l| &mut l.obstacles),
        layer(setup, "Roads", |l| &mut l.roads),
        layer(setup, "Cities", |l| &mut l.cities),
        switch(setup, "Fuel Range (RSV)", |s| &mut s.fuel_range),
        reserve(setup),
        switch(setup, "Glide Range Ring", |s| &mut s.glide_ring),
        switch(setup, "Sel Alt Intercept Arc", |s| &mut s.altitude_arc),
    ]
}

fn lines(suite: &Suite) -> Vec<Row> {
    let mut rows = track::rows(suite);
    rows.push(switch(suite.settings.map, "Best Airport Line", |s| {
        &mut s.best_airport_line
    }));
    rows
}

fn airports(setup: MapSetup) -> Vec<Row> {
    vec![
        shown(setup, "Large Airports", |s| &mut s.airports.large),
        shown(setup, "Medium Airports", |s| &mut s.airports.medium),
        shown(setup, "Small Airports", |s| &mut s.airports.small),
        text_size(setup, |s| &mut s.airports.text),
        shown(setup, "Runway Extensions", |s| {
            &mut s.airports.runway_extensions
        }),
        shown(setup, "Runway Numbers", |s| &mut s.airports.runway_numbers),
        shown(setup, "Visual Rpt Points", |s| {
            &mut s.airports.visual_points
        }),
        switch(setup, "Airport Diagrams", |s| &mut s.airports.diagrams),
    ]
}

fn navaids(setup: MapSetup) -> Vec<Row> {
    let airways = [
        ("Off", Airways::Off),
        ("Low", Airways::Low),
        ("High", Airways::High),
        ("Both", Airways::Both),
    ];
    vec![
        shown(setup, "VORs", |s| &mut s.navaids.vors),
        shown(setup, "NDBs", |s| &mut s.navaids.ndbs),
        shown(setup, "Intersections", |s| &mut s.navaids.fixes),
        shown(setup, "User Waypoints", |s| &mut s.navaids.user_points),
        text_size(setup, |s| &mut s.navaids.text),
        named(setup, "Airways", setup.navaids.airways, airways, |s, v| {
            s.navaids.airways = v;
        }),
    ]
}

fn airspaces(setup: MapSetup) -> Vec<Row> {
    let labels = [("Off", Shown::Off), ("Auto", Shown::Auto)];
    let mut rows = Vec::new();
    if setup.map_type == MapType::Vfr {
        rows.push(switch(setup, "Highlight by Altitude", |s| {
            &mut s.airspaces.by_altitude
        }));
    }
    rows.extend([
        ranges(setup, "Altitude Labels", &labels, |s| {
            &mut s.airspaces.labels
        }),
        shown(setup, "Class B/TMA", |s| &mut s.airspaces.class_b),
        shown(setup, "Class C/TCA", |s| &mut s.airspaces.class_c),
        shown(setup, "Class D", |s| &mut s.airspaces.class_d),
        shown(setup, "Restricted", |s| &mut s.airspaces.restricted),
        shown(setup, "MOA (Military)", |s| &mut s.airspaces.military),
        shown(setup, "Warning Areas", |s| &mut s.airspaces.warning),
        shown(setup, "Alert Areas", |s| &mut s.airspaces.alert),
        shown(setup, "Other/ADIZ", |s| &mut s.airspaces.other),
    ]);
    rows
}
