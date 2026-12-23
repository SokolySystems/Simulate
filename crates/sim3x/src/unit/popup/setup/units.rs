//! The setup of units, of the clock and of positions.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::settings::{
    LocationFormat, MapDatum, PositionSetup, PressureUnit, TimeFormat, TimeSetup, Units,
};

use super::super::super::View;
use super::super::super::act::{Act, Choices, Popup};
use super::super::super::fields::offset_s;
use super::super::super::forms::Row;
use super::{choice, set};

/// What the time zone changes by at each touch, minutes.
const ZONE_STEP_MIN: i16 = 15;
/// The most that local time is behind and ahead, minutes.
const ZONES_MIN: [i16; 2] = [-12 * 60, 14 * 60];

/// The units.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.units;
    let pressures = [
        ("Inches (Hg)", PressureUnit::Inches),
        ("Millibars (Mb)", PressureUnit::Millibars),
        ("Hectopascals (HPa)", PressureUnit::Hectopascals),
    ];
    let pick = |name, now, names: [(&str, bool); 2], put: fn(&mut Units, bool)| {
        choice(&setup, name, now, &names, move |s, v| {
            put(s, v);
            Setting::Units(*s)
        })
    };
    vec![
        pick(
            "Air Temperature",
            setup.fahrenheit,
            [("Fahrenheit (°F)", true), ("Celsius (°C)", false)],
            |s, v| s.fahrenheit = v,
        ),
        choice(
            &setup,
            "Baro Pressure",
            setup.pressure,
            &pressures,
            |s, v| {
                s.pressure = v;
                Setting::Units(*s)
            },
        ),
        pick(
            "Weight",
            setup.kilograms,
            [("Pounds (lbs)", false), ("Kilograms (kg)", true)],
            |s, v| s.kilograms = v,
        ),
    ]
}

/// The clock.
pub(super) fn time(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.time;
    let formats = [
        ("12 Hour", TimeFormat::Twelve),
        ("24 Hour", TimeFormat::TwentyFour),
        ("UTC", TimeFormat::Utc),
    ];
    // By hand it goes on from what the position gave.
    let present = (offset_s(view.suite) / 60.0).round() as i16;
    let by_hand = setup.offset_min.unwrap_or(present);
    let mut rows = vec![
        choice(&setup, "Time Format", setup.format, &formats, |s, v| {
            s.format = v;
            Setting::Time(*s)
        }),
        choice(
            &setup,
            "Time Zone",
            setup.offset_min,
            &[("Auto", None), ("Manual", Some(by_hand))],
            |s: &mut TimeSetup, v| {
                s.offset_min = v;
                Setting::Time(*s)
            },
        ),
    ];
    if let Some(offset) = setup.offset_min {
        let [least, most] = ZONES_MIN;
        let stepped = |by: i16| {
            let mut changed = setup;
            changed.offset_min = Some((offset + by).clamp(least, most));
            set(Setting::Time(changed))
        };
        let sign = if offset < 0 { '-' } else { '+' };
        let (hours, minutes) = (offset.abs() / 60, offset.abs() % 60);
        rows.push(Row::Steps(
            "UTC Offset",
            format!("{sign}{hours:02}:{minutes:02}"),
            Box::new([stepped(-ZONE_STEP_MIN), stepped(ZONE_STEP_MIN)]),
            None,
        ));
    }
    rows
}

/// How positions are written.
pub(super) fn position(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.position;
    let formats = [
        ("hddd.ddddd°", LocationFormat::Degrees),
        ("hddd°mm.mmm'", LocationFormat::Minutes),
        ("hddd°mm'ss.s\"", LocationFormat::Seconds),
        ("UTM UPS", LocationFormat::Grid),
    ];
    let data = [
        ("WGS 84", MapDatum::Wgs84),
        ("NAD83", MapDatum::Nad83),
        ("NAD27 CONUS", MapDatum::Nad27),
        ("European 1950", MapDatum::European1950),
        ("Ord Srvy GB", MapDatum::Osgb36),
        ("Tokyo", MapDatum::Tokyo),
    ];
    vec![
        choice(&setup, "Location Format", setup.format, &formats, |s, v| {
            s.format = v;
            Setting::Position(*s)
        }),
        choice(&setup, "Map Datum", setup.datum, &data, |s, v| {
            s.datum = v;
            Setting::Position(*s)
        }),
    ]
}

/// The menu of the position setup.
pub(crate) fn position_menu() -> Popup {
    let defaults = Setting::Position(PositionSetup::default());
    Popup::Choices(Box::new(Choices {
        title: "Position Menu".to_owned(),
        options: vec![(
            "Restore Defaults".to_owned(),
            Act::SendClose(Command::Set(defaults)),
        )],
        chosen: None,
    }))
}
