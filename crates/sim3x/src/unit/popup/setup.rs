//! The setup pages.

use sim_glass::{Rect, Ui};

mod flying;

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::settings::{
    AlarmSetup, ColourMode, DataBarSetup, DisplaySetup, NextWaypointAlarm, Side, SoundSetup,
    TimeFormat, TimeSetup, Units,
};

use super::super::View;
use super::super::act::{Act, Entry, ListId, NumberFor, Popup, Setup};
use super::super::forms::{self, Row};
use super::super::page;

/// Draws a page of the setup.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, page: Setup) {
    let (title, rows) = match page {
        Setup::DataBar => ("Data Bar Setup", data_bar(view)),
        Setup::Display => ("Display Setup", display(view)),
        Setup::Sound => ("Sound Setup", sound(view)),
        Setup::Units => ("Units Setup", units(view)),
        Setup::Time => ("Time Setup", time(view)),
        Setup::Map => ("Map Setup", Vec::new()),
        Setup::Position => ("Position Setup", position(view)),
        Setup::Alarms => ("Alarms Setup", alarms(view)),
        Setup::Airspace => ("Airspace Alarms", airspace(view)),
        Setup::Pfd => ("PFD Setup", flying::pfd(view)),
        Setup::Transponder => ("Transponder Setup", flying::transponder(view)),
        Setup::Autopilot => ("Autopilot Setup", flying::autopilot(view)),
        Setup::Director => ("Flight Director Setup", flying::director(view)),
        Setup::Navigation => ("Navigation Setup", flying::navigation(view)),
        Setup::Keyboard => ("Keyboard Setup", flying::keyboard(view)),
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    if page == Setup::Map {
        page::map_setup(ui, view, inside);
        return;
    }
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

fn set(setting: Setting) -> Act {
    Act::Send(Command::Set(setting))
}

/// A choice among the values of a group of settings.
fn choice<G: Clone, T: Copy + PartialEq>(
    group: &G,
    name: &str,
    now: T,
    values: &[(&str, T)],
    put: impl Fn(&mut G, T) -> Setting,
) -> Row {
    let chosen = values.iter().position(|(_, value)| *value == now);
    let options = values
        .iter()
        .map(|(label, value)| {
            let mut changed = group.clone();
            let setting = put(&mut changed, *value);
            ((*label).to_owned(), Act::SendClose(Command::Set(setting)))
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}

fn data_bar(view: &View<'_>) -> Vec<Row> {
    let setup = &view.suite.settings.data_bar;
    let with = |change: fn(&mut DataBarSetup)| {
        let mut changed = setup.clone();
        change(&mut changed);
        set(Setting::DataBar(changed))
    };
    let mut rows = vec![
        Row::switch(
            "User Timer Button",
            setup.timer,
            with(|s| s.timer = !s.timer),
        ),
        Row::switch(
            "Audio Panel Button",
            setup.audio,
            with(|s| s.audio = !s.audio),
        ),
        Row::Heading("Data Fields"),
    ];
    for (index, field) in setup.fields.iter().enumerate() {
        rows.push(Row::Value(
            format!("Field {}", index + 1),
            field.title().to_owned(),
            Act::Open(Popup::BarField(index)),
        ));
    }
    rows
}

fn display(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.display;
    let toggled = |name: &str, on: bool, change: fn(&mut DisplaySetup)| {
        let mut changed = setup;
        change(&mut changed);
        Row::switch(name, on, set(Setting::Display(changed)))
    };
    let mut rows = Vec::from(display_choices(setup));
    rows.push(toggled("Automatic Backlight", setup.photocell, |s| {
        s.photocell = !s.photocell;
    }));
    rows.extend([
        toggled("Hold BACK to Split", setup.back_splits, |s| {
            s.back_splits = !s.back_splits;
        }),
        toggled("Map Zoom Buttons", setup.zoom_buttons, |s| {
            s.zoom_buttons = !s.zoom_buttons;
        }),
        toggled("Reverse Zoom Knob", setup.zoom_reversed, |s| {
            s.zoom_reversed = !s.zoom_reversed;
        }),
        toggled("Checklists Main Page", setup.checklist_page, |s| {
            s.checklist_page = !s.checklist_page;
        }),
    ]);
    rows
}

/// What of the display is chosen from a list.
fn display_choices(setup: DisplaySetup) -> [Row; 5] {
    let sides = [("Left", Side::Left), ("Right", Side::Right)];
    let palettes = [
        ("Day", ColourMode::Day),
        ("Night", ColourMode::Night),
        ("Auto", ColourMode::Auto),
    ];
    let names: Vec<String> = (1..=10_u8).map(|step| format!("{}%", step * 10)).collect();
    let levels = (1..=10_u8).map(|step| f32::from(step) / 10.0);
    let lights: Vec<(&str, f32)> = names.iter().map(String::as_str).zip(levels).collect();
    [
        choice(
            &setup,
            "Backlight Intensity",
            setup.backlight,
            &lights,
            |s, v| {
                s.backlight = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "PFD Split Screen Side",
            setup.split_side,
            &sides,
            |s, v| {
                s.split_side = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Startup Layout",
            setup.starts_split,
            &[("Split", true), ("Full", false)],
            |s, v| {
                s.starts_split = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Map Colors",
            setup.map_colours,
            &palettes,
            |s, v| {
                s.map_colours = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Chart Colors",
            setup.chart_colours,
            &palettes,
            |s, v| {
                s.chart_colours = v;
                Setting::Display(*s)
            },
        ),
    ]
}

fn sound(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.sound;
    let toggled = |change: fn(&mut SoundSetup)| {
        let mut changed = setup;
        change(&mut changed);
        set(Setting::Sound(changed))
    };
    let levels = [
        ("Off", 0.0),
        ("25%", 0.25),
        ("50%", 0.5),
        ("80%", 0.8),
        ("100%", 1.0),
    ];
    vec![
        choice(&setup, "Message Volume", setup.messages, &levels, |s, v| {
            s.messages = v;
            Setting::Sound(*s)
        }),
        Row::switch(
            "Altitude Alerter",
            setup.altitude,
            toggled(|s| s.altitude = !s.altitude),
        ),
        Row::switch(
            "Minimums Alert",
            setup.minimums,
            toggled(|s| s.minimums = !s.minimums),
        ),
        Row::switch(
            "Traffic N/A Alert",
            setup.traffic_lost,
            toggled(|s| s.traffic_lost = !s.traffic_lost),
        ),
    ]
}

fn units(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.units;
    let pick = |name, now, names: [(&str, bool); 2], put: fn(&mut Units, bool)| {
        choice(&setup, name, now, &names, move |s, v| {
            put(s, v);
            Setting::Units(*s)
        })
    };
    vec![
        pick(
            "Outside Temperature",
            setup.fahrenheit,
            [("Celsius", false), ("Fahrenheit", true)],
            |s, v| s.fahrenheit = v,
        ),
        pick(
            "Barometric Pressure",
            setup.hectopascals,
            [("Inches", false), ("Hectopascals", true)],
            |s, v| s.hectopascals = v,
        ),
        pick(
            "Weight",
            setup.kilograms,
            [("Pounds", false), ("Kilograms", true)],
            |s, v| s.kilograms = v,
        ),
    ]
}

fn time(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.time;
    let formats = [
        ("Local 12hr", TimeFormat::Twelve),
        ("Local 24hr", TimeFormat::TwentyFour),
        ("UTC", TimeFormat::Utc),
    ];
    let names: Vec<(String, Option<i16>)> = std::iter::once(("Automatic".to_owned(), None))
        .chain((-12..=14_i16).map(|hour| (format!("UTC{hour:+}"), Some(hour * 60))))
        .collect();
    let zones: Vec<(&str, Option<i16>)> = names.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    vec![
        choice(&setup, "Time Format", setup.format, &formats, |s, v| {
            s.format = v;
            Setting::Time(*s)
        }),
        choice(
            &setup,
            "Time Zone",
            setup.offset_min,
            &zones,
            |s: &mut TimeSetup, v| {
                s.offset_min = v;
                Setting::Time(*s)
            },
        ),
    ]
}

fn position(view: &View<'_>) -> Vec<Row> {
    let deg = view.suite.flight.variation_deg;
    let side = if deg < 0.0 { "W" } else { "E" };
    vec![
        Row::Fact("Location Format".to_owned(), "hddd°mm.mmm'".to_owned()),
        Row::Fact("Map Datum".to_owned(), "WGS 84".to_owned()),
        Row::Fact("Heading".to_owned(), "Magnetic".to_owned()),
        Row::Fact(
            "Magnetic Variation".to_owned(),
            format!("{:.0}° {side}", deg.abs()),
        ),
    ]
}

fn alarms(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.alarms;
    let changed = |change: fn(&mut AlarmSetup)| {
        let mut changed = setup;
        change(&mut changed);
        set(Setting::Alarms(changed))
    };
    let next = [
        ("Off", NextWaypointAlarm::Off),
        ("Distance", NextWaypointAlarm::Distance(1.0)),
        ("Time", NextWaypointAlarm::Time(30.0)),
        ("Turn", NextWaypointAlarm::Turn),
    ];
    let same = |a: NextWaypointAlarm, b: NextWaypointAlarm| {
        std::mem::discriminant(&a) == std::mem::discriminant(&b)
    };
    let now = next
        .iter()
        .map(|(_, alarm)| *alarm)
        .find(|alarm| same(*alarm, setup.next_waypoint));
    let mut rows = vec![
        Row::switch(
            "Arrival",
            setup.arrival_nm.is_some(),
            changed(|s| s.arrival_nm = s.arrival_nm.is_none().then_some(1.0)),
        ),
        choice(
            &setup,
            "Next Waypoint",
            now.unwrap_or(NextWaypointAlarm::Turn),
            &next,
            |s, v| {
                s.next_waypoint = v;
                Setting::Alarms(*s)
            },
        ),
        Row::switch(
            "Proximity",
            setup.proximity,
            changed(|s| s.proximity = !s.proximity),
        ),
        Row::switch(
            "Fuel Tank Reminder",
            setup.fuel_tank_min.is_some(),
            changed(|s| s.fuel_tank_min = s.fuel_tank_min.is_none().then_some(30)),
        ),
    ];
    if let NextWaypointAlarm::Distance(nm) = setup.next_waypoint {
        let entry = Entry::Number(NumberFor::WaypointDistance);
        let shown = format!("{nm:.1} NM");
        rows.insert(2, Row::typed("Waypoint Distance", shown, entry));
    }
    if let Some(nm) = setup.arrival_nm {
        let entry = Entry::Number(NumberFor::ArrivalAlarm);
        rows.insert(
            1,
            Row::typed("Arrival Distance", format!("{nm:.1} NM"), entry),
        );
    }
    if let Some(minutes) = setup.fuel_tank_min {
        let entry = Entry::Number(NumberFor::TankInterval);
        rows.push(Row::typed("Tank Interval", format!("{minutes} MIN"), entry));
    }
    rows.push(Row::Button(
        "Airspace Alarms...".to_owned(),
        Act::Open(Popup::Setup(Setup::Airspace)),
    ));
    rows
}

fn airspace(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.alarms;
    let names = [
        "Class B/TMA",
        "Class C/TCA",
        "Class D",
        "Restricted",
        "MOA (Military)",
        "Other/ADIZ",
    ];
    names
        .iter()
        .zip(setup.airspace)
        .enumerate()
        .map(|(index, (name, on))| {
            let mut changed = setup;
            if let Some(switch) = changed.airspace.get_mut(index) {
                *switch = !on;
            }
            Row::switch(name, on, set(Setting::Alarms(changed)))
        })
        .collect()
}
