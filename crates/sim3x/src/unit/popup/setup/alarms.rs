//! The setup of the alarms.

use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::{AlarmSetup, NextWaypointAlarm};

use super::super::super::View;
use super::super::super::act::{Act, Entry, NumberFor};
use super::super::super::forms::Row;
use super::{choice, either, set};

const ON_OFF: [&str; 2] = ["On", "Off"];
/// Names of the airspaces, in the order of their switches.
const AIRSPACES: [&str; 7] = [
    "Class B/TMA",
    "Class C/TCA",
    "Class D",
    "Restricted",
    "MOA (Military)",
    "Other/ADIZ",
    "Euro Airway",
];
/// What the reminders begin with once they are turned on: minutes and gallons.
const TANK_MIN: u16 = 30;
const TANK_GAL: f64 = 5.0;

/// The alarms.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.alarms;
    let mut rows = vec![either(
        &setup,
        "Arrival",
        setup.arrival_nm.is_some(),
        ON_OFF,
        |s, on| {
            s.arrival_nm = on.then(|| s.arrival_nm.unwrap_or(1.0));
            Setting::Alarms(*s)
        },
    )];
    if let Some(nm) = setup.arrival_nm {
        let entry = Entry::Number(NumberFor::ArrivalAlarm);
        rows.push(Row::typed("Arrival Distance", format!("{nm:.1} NM"), entry));
    }
    next_waypoint(&setup, &mut rows);
    rows.push(either(
        &setup,
        "Proximity Waypoint",
        setup.proximity,
        ON_OFF,
        |s, on| {
            s.proximity = on;
            Setting::Alarms(*s)
        },
    ));
    tanks(&setup, &mut rows);
    rows
}

fn next_waypoint(setup: &AlarmSetup, rows: &mut Vec<Row>) {
    let now = setup.next_waypoint;
    let (nm, time) = match now {
        NextWaypointAlarm::Off => (
            NextWaypointAlarm::Distance(1.0),
            NextWaypointAlarm::Time(15),
        ),
        NextWaypointAlarm::Distance(_) => (now, NextWaypointAlarm::Time(15)),
        NextWaypointAlarm::Time(_) => (NextWaypointAlarm::Distance(1.0), now),
    };
    let kinds = [
        ("Off", NextWaypointAlarm::Off),
        ("Distance", nm),
        ("Time", time),
    ];
    rows.push(choice(setup, "Next Waypoint", now, &kinds, |s, v| {
        s.next_waypoint = v;
        Setting::Alarms(*s)
    }));
    match now {
        NextWaypointAlarm::Off => {}
        NextWaypointAlarm::Distance(nm) => {
            let entry = Entry::Number(NumberFor::WaypointDistance);
            rows.push(Row::typed(
                "Waypoint Distance",
                format!("{nm:.1} NM"),
                entry,
            ));
        }
        NextWaypointAlarm::Time(seconds) => rows.push(Row::Steps(
            "Waypoint Time",
            format!("{:02}:{:02}", seconds / 60, seconds % 60),
            Box::new([-1, 1].map(|steps| {
                let mut changed = *setup;
                changed.next_waypoint =
                    NextWaypointAlarm::Time(NextWaypointAlarm::stepped(seconds, steps));
                set(Setting::Alarms(changed))
            })),
            None,
        )),
    }
}

/// The two reminders to change tanks: after so long, and after so much fuel.
fn tanks(setup: &AlarmSetup, rows: &mut Vec<Row>) {
    let timed = setup.fuel_tank_min;
    rows.push(either(
        setup,
        "Fuel Tank Reminder",
        timed.is_some(),
        ON_OFF,
        |s, on| {
            s.fuel_tank_min = on.then(|| s.fuel_tank_min.unwrap_or(TANK_MIN));
            Setting::Alarms(*s)
        },
    ));
    if let Some(minutes) = timed {
        let stepped = [-1, 1].map(|steps| {
            let mut changed = *setup;
            changed.fuel_tank_min = Some(AlarmSetup::tank_interval_stepped(minutes, steps));
            set(Setting::Alarms(changed))
        });
        let entry = Act::Enter(Entry::Number(NumberFor::TankInterval));
        rows.push(Row::Steps(
            "Reminder Interval",
            format!("{minutes} MIN"),
            Box::new(stepped),
            Some(entry),
        ));
    }
    rows.push(either(
        setup,
        "Fuel Used Reminder",
        setup.fuel_tank_gal.is_some(),
        ON_OFF,
        |s, on| {
            s.fuel_tank_gal = on.then(|| s.fuel_tank_gal.unwrap_or(TANK_GAL));
            Setting::Alarms(*s)
        },
    ));
    if let Some(gal) = setup.fuel_tank_gal {
        let entry = Entry::Number(NumberFor::TankFuel);
        rows.push(Row::typed(
            "Fuel Used Interval",
            format!("{gal:.1} GAL"),
            entry,
        ));
    }
}

/// The airspaces that are told of.
pub(super) fn airspace(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.alarms;
    let switches = AIRSPACES.iter().zip(setup.airspace).enumerate();
    switches
        .map(|(index, (name, on))| {
            either(&setup, name, on, ON_OFF, move |s, on| {
                if let Some(switch) = s.airspace.get_mut(index) {
                    *switch = on;
                }
                Setting::Alarms(*s)
            })
        })
        .collect()
}
