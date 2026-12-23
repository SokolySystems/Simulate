//! The setup of the bar along the top.

use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::{BAR_FIELDS, DataBarSetup, Side};

use super::super::super::View;
use super::super::super::act::{Act, Popup};
use super::super::super::forms::Row;
use super::choice;

const SIDES: [(&str, Side); 2] = [("Left", Side::Left), ("Right", Side::Right)];
const ABLE: [(&str, bool); 2] = [("Enabled", true), ("Disabled", false)];

pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = &view.suite.settings.data_bar;
    let mut rows = radios(setup);
    rows.extend(audio(setup));
    rows.extend([
        timer(setup),
        most_fields(setup),
        Row::Heading("Data Fields"),
    ]);
    for (index, field) in setup.fields.iter().enumerate() {
        rows.push(Row::Value(
            format!("Field {}", index + 1),
            field.title().to_owned(),
            Act::Open(Popup::BarField(index)),
        ));
    }
    rows
}

/// The button that splits the screen, the communication radios and the transponder.
fn radios(setup: &DataBarSetup) -> Vec<Row> {
    let sides = [
        ("Auto", None),
        ("Left", Some(Side::Left)),
        ("Right", Some(Side::Right)),
    ];
    let name = "Mode Button Screen Side";
    let mode = choice(setup, name, setup.mode_side, &sides, |s, side| {
        s.mode_side = side;
        Setting::DataBar(s.clone())
    });
    let name = "COM Radio Volume Indicator";
    let shown = [("Show", true), ("Hide", false)];
    let indicator = choice(setup, name, setup.com_volume, &shown, |s, shown| {
        s.com_volume = shown;
        Setting::DataBar(s.clone())
    });
    let name = "COM Radio Volume Shortcut";
    let shortcut = choice(setup, name, setup.com_shortcut, &ABLE, |s, on| {
        s.com_shortcut = on;
        Setting::DataBar(s.clone())
    });
    let name = "Transponder Screen Side";
    let transponder = choice(setup, name, setup.transponder_side, &SIDES, |s, side| {
        s.transponder_side = side;
        Setting::DataBar(s.clone())
    });
    vec![mode, indicator, shortcut, transponder]
}

fn audio(setup: &DataBarSetup) -> [Row; 3] {
    let name = "Audio Panel Screen Side";
    let side = choice(setup, name, setup.audio_side, &SIDES, |s, side| {
        s.audio_side = side;
        Setting::DataBar(s.clone())
    });
    let name = "Audio Panel Controls";
    let sizes = [("Normal", false), ("Minimized", true)];
    let controls = choice(setup, name, setup.audio_minimized, &sizes, |s, small| {
        s.audio_minimized = small;
        Setting::DataBar(s.clone())
    });
    let name = "Audio Panel Volume Shortcut";
    let shortcut = choice(setup, name, setup.audio_shortcut, &ABLE, |s, on| {
        s.audio_shortcut = on;
        Setting::DataBar(s.clone())
    });
    [side, controls, shortcut]
}

fn timer(setup: &DataBarSetup) -> Row {
    let places = [
        ("Hide", None),
        ("Show on Left", Some(Side::Left)),
        ("Show on Right", Some(Side::Right)),
    ];
    let name = "User Timer Button";
    choice(setup, name, setup.timer, &places, |s, side| {
        s.timer = side;
        Setting::DataBar(s.clone())
    })
}

/// How many fields the bar shows at most.
fn most_fields(setup: &DataBarSetup) -> Row {
    let names: Vec<String> = (1..=BAR_FIELDS).map(|count| count.to_string()).collect();
    let counts: Vec<(&str, u8)> = names.iter().map(String::as_str).zip(1..).collect();
    let name = "Max Displayed Field Count";
    choice(setup, name, setup.most_fields, &counts, |s, count| {
        s.most_fields = count;
        Setting::DataBar(s.clone())
    })
}
