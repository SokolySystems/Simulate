//! The setup of the display and of what it sounds.

use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::{
    BacklightControl, ColourMode, DisplaySetup, Side, SoundSetup, StartupPage,
};

use super::super::super::View;
use super::super::super::act::Slider;
use super::super::super::forms::Row;
use super::{choice, either};

const SIDES: [(&str, Side); 2] = [("Left", Side::Left), ("Right", Side::Right)];
const COLOURS: [(&str, ColourMode); 3] = [
    ("Day", ColourMode::Day),
    ("Night", ColourMode::Night),
    ("Auto", ColourMode::Auto),
];
const FIRST_PAGES: [(&str, StartupPage); 7] = [
    ("Auto", StartupPage::Auto),
    ("Map", StartupPage::Map),
    ("Charts", StartupPage::Charts),
    ("Active FPL", StartupPage::Plan),
    ("Weather", StartupPage::Weather),
    ("Terrain", StartupPage::Terrain),
    ("Info", StartupPage::Info),
];

/// The display.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.display;
    let mut rows = backlight(view, setup);
    rows.extend(screens(setup));
    rows.extend(maps(setup));
    rows
}

/// How bright the display is. The dimmer of the cockpit is offered where it is wired.
fn backlight(view: &View<'_>, setup: DisplaySetup) -> Vec<Row> {
    let mut controls = vec![
        ("Manual", BacklightControl::Manual),
        ("Photo Cell", BacklightControl::PhotoCell),
    ];
    if view.suite.sensed.light_bus.is_some() {
        controls.insert(1, ("Light Bus", BacklightControl::LightBus));
    }
    let now = setup.backlight_control;
    let mut rows = vec![choice(
        &setup,
        "Backlight Control",
        now,
        &controls,
        |s, v| {
            s.backlight_control = v;
            Setting::Display(*s)
        },
    )];
    if now == BacklightControl::Manual {
        let intensity = "Backlight Intensity";
        rows.push(Row::Slider(intensity, Slider::Backlight, setup.backlight));
    }
    rows
}

/// What is on the screen and where.
fn screens(setup: DisplaySetup) -> [Row; 6] {
    [
        choice(
            &setup,
            "Startup Page",
            setup.startup_page,
            &FIRST_PAGES,
            |s, v| {
                s.startup_page = v;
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
            "Toggle Split Screen with BACK Key",
            setup.back_splits,
            &[("Disable", false), ("Enable", true)],
            |s, v| {
                s.back_splits = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "PFD Split Screen Side",
            setup.split_side,
            &SIDES,
            |s, v| {
                s.split_side = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "EIS Screen Side",
            setup.engine_side,
            &SIDES,
            |s, v| {
                s.engine_side = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Checklists Main Page",
            setup.checklist_page,
            &[("Show", true), ("Hide", false)],
            |s, v| {
                s.checklist_page = v;
                Setting::Display(*s)
            },
        ),
    ]
}

/// How maps look and are worked.
fn maps(setup: DisplaySetup) -> [Row; 5] {
    [
        choice(
            &setup,
            "On-Screen Zoom Buttons",
            setup.zoom_buttons,
            &[("Show", true), ("Hide", false)],
            |s, v| {
                s.zoom_buttons = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Knob Zoom Action",
            setup.zoom_reversed,
            &[("Normal", false), ("Reverse", true)],
            |s, v| {
                s.zoom_reversed = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Map Color Mode",
            setup.map_colours,
            &COLOURS,
            |s, v| {
                s.map_colours = v;
                Setting::Display(*s)
            },
        ),
        choice(
            &setup,
            "Chart Color Mode",
            setup.chart_colours,
            &COLOURS,
            |s, v| {
                s.chart_colours = v;
                Setting::Display(*s)
            },
        ),
        either(
            &setup,
            "Screenshot",
            setup.screenshots,
            ["Enabled", "Disabled"],
            |s, v| {
                s.screenshots = v;
                Setting::Display(*s)
            },
        ),
    ]
}

/// What is heard.
pub(super) fn sound(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.sound;
    let heard = |name, on, put: fn(&mut SoundSetup, bool)| {
        either(&setup, name, on, ["Enabled", "Disabled"], move |s, v| {
            put(s, v);
            Setting::Sound(*s)
        })
    };
    vec![
        Row::Slider("Message Volume", Slider::MessageVolume, setup.messages),
        heard("Traffic N/A Alert", setup.traffic_lost, |s, v| {
            s.traffic_lost = v;
        }),
        heard("Altitude Alert", setup.altitude, |s, v| s.altitude = v),
        heard("Minimums Alert", setup.minimums, |s, v| s.minimums = v),
    ]
}
