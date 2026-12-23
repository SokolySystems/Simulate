//! Every combination of modes that can be reached, by any key and any change of what is
//! received, keeps the rules that hold for all of them.

use alloc::collections::btree_map::Entry;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::super::{Afcs, AfcsKey, Disconnect, Lateral, Vertical};
use super::table;
use crate::command::{Command, NavCommand};
use crate::demo::{Flier, STEP_S};
use crate::suite::Suite;
use crate::suite::fms::PlanCommand;
use crate::suite::nav::NavSource;

const KEYS: [AfcsKey; 19] = [
    AfcsKey::Autopilot,
    AfcsKey::Director,
    AfcsKey::Level,
    AfcsKey::Heading,
    AfcsKey::Track,
    AfcsKey::Nav,
    AfcsKey::Approach,
    AfcsKey::Altitude,
    AfcsKey::VerticalSpeed,
    AfcsKey::Airspeed,
    AfcsKey::VerticalNav,
    AfcsKey::Wheel(3),
    AfcsKey::Wheel(-3),
    AfcsKey::Bank(2),
    AfcsKey::YawDamper,
    AfcsKey::TakeoffGoAround,
    AfcsKey::Disconnect,
    AfcsKey::Acknowledge,
    AfcsKey::Protection,
];

/// What the avionics may find around them, with nothing lost.
fn surroundings() -> Vec<Suite> {
    let suite = |flier: Flier| flier.suite;
    let mut around = Vec::from([
        suite(table::cruise()),
        suite(table::on_course()),
        suite(table::beside_course()),
        suite(table::on_radial()),
        suite(table::on_localizer()),
        suite(table::at_localizer(278.0, 9.0, 130.0)),
        suite(table::at_localizer(270.0, 9.0, 270.0)),
    ]);
    // Climbing to the selected altitude, nearly there, and level at it.
    for (below_ft, vs_fpm) in [(90.0, 600.0), (30.0, 600.0), (0.0, 0.0)] {
        let mut climbing = table::on_course();
        table::select_altitude(&mut climbing, 3_000.0 + below_ft);
        if let Some(air) = &mut climbing.suite.sensed.air {
            air.vs_fpm = vs_fpm;
        }
        around.push(climbing.suite);
    }
    // On the glide slope, and on a localizer that came by itself.
    let mut on_slope = table::on_localizer();
    table::press(&mut on_slope, &[AfcsKey::Autopilot, AfcsKey::Approach]);
    table::press(&mut on_slope, &[AfcsKey::Altitude]);
    table::until_vertical(&mut on_slope, 300.0, Vertical::Glideslope);
    around.push(on_slope.suite);
    for (key, source) in [("I09", NavSource::Gps), ("R09", NavSource::Gps)] {
        let mut inbound = Flier::at(270.0, 36.0, 90.0);
        inbound.altitude_ft = 2_000.0;
        table::select_altitude(&mut inbound, 5_000.0);
        table::load(&mut inbound, key);
        inbound.send(Command::Plan(PlanCommand::ActivateApproach));
        inbound.send(Command::Nav(NavCommand::Source(source)));
        inbound.fly(0.2);
        around.push(inbound.suite.clone());
        let keys = [AfcsKey::Autopilot, AfcsKey::Altitude, AfcsKey::Approach];
        table::press(&mut inbound, &keys);
        inbound.fly_until(1_500.0, |f| f.suite.afcs.vertical.is_approach_path());
        around.push(inbound.suite);
    }
    // Before, on and at the end of a descent.
    let mut descent = table::descent(1_500.0);
    around.push(descent.suite.clone());
    table::until_vertical(&mut descent, 1_200.0, Vertical::Profile);
    around.push(descent.suite.clone());
    table::until_vertical(&mut descent, 1_200.0, Vertical::ProfileCapture);
    around.push(descent.suite);
    around
}

/// The same, with each thing lost that can be.
fn losses(whole: &Suite) -> Vec<Suite> {
    type Loss = fn(&mut Suite);
    let losses: [Loss; 9] = [
        |_| {},
        |s| s.sensed.on_ground = true,
        |s| s.sensed.air = None,
        |s| s.sensed.attitude = None,
        |s| {
            if let Some(attitude) = &mut s.sensed.attitude {
                attitude.heading_deg = None;
            }
        },
        |s| {
            s.sensed.gps = None;
            s.navigate();
        },
        |s| {
            s.sensed.nav = [None, None];
            s.navigate();
        },
        |s| s.sensed.servos.available = false,
        |s| s.sensed.servos.disconnect_held = true,
    ];
    losses
        .iter()
        .map(|lose| {
            let mut suite = whole.clone();
            lose(&mut suite);
            suite
        })
        .collect()
}

/// What tells two states apart; times and references do not. The search meets most states
/// thousands of times, so this is no text.
type Key = [u8; 11];

fn key_of(afcs: &Afcs) -> Key {
    let lateral = |mode: Option<Lateral>| mode.map_or(0, |mode| mode as u8 + 1);
    let vertical = |mode: Option<Vertical>| mode.map_or(0, |mode| mode as u8 + 1);
    let alert = match afcs.disconnect {
        None => 0,
        Some(Disconnect::Manual(_)) => 1,
        Some(Disconnect::Automatic) => 2,
    };
    [
        afcs.director.into(),
        afcs.engaged.into(),
        lateral(afcs.lateral_armed),
        lateral(Some(afcs.lateral)),
        vertical(Some(afcs.vertical)),
        vertical(afcs.altitude_armed),
        vertical(afcs.path_armed),
        alert,
        afcs.rejoin as u8,
        afcs.began_at_ft.is_some().into(),
        afcs.source_switched.into(),
    ]
}

/// The modes of a state in words.
fn modes(afcs: &Afcs) -> String {
    format!(
        "director {} autopilot {} {:?}, armed {:?} | {:?}, armed {:?} {:?} | {:?}",
        afcs.director,
        afcs.engaged,
        afcs.lateral,
        afcs.lateral_armed,
        afcs.vertical,
        afcs.altitude_armed,
        afcs.path_armed,
        afcs.disconnect,
    )
}

/// The rules every state keeps.
fn broken_rule(afcs: &Afcs) -> Option<&'static str> {
    let armed_altitude = match afcs.vertical {
        _ if !afcs.director => afcs.altitude_armed.is_none(),
        mode if mode.captures() => afcs.altitude_armed == Some(Vertical::Altitude),
        // Without air data there is no altitude to look for.
        mode if mode.seeks_altitude() => afcs.altitude_armed.is_none_or(Vertical::captures),
        _ => afcs.altitude_armed.is_none(),
    };
    let on = |lateral| afcs.lateral == lateral || afcs.lateral_armed == Some(lateral);
    let nothing_armed = afcs.lateral_armed.is_none() && afcs.path_armed.is_none();
    let rules = [
        (
            afcs.director || !afcs.engaged,
            "the autopilot follows a director",
        ),
        (
            afcs.director || nothing_armed,
            "nothing is armed without a director",
        ),
        (
            armed_altitude,
            "the armed altitude belongs to the vertical mode",
        ),
        (
            afcs.lateral_armed != Some(afcs.lateral),
            "a mode is not both active and armed",
        ),
        (
            afcs.lateral_armed.is_none_or(Lateral::navigates),
            "only a course is armed",
        ),
        (
            afcs.path_armed != Some(afcs.vertical),
            "a path is not both active and armed",
        ),
        (
            afcs.path_armed != Some(Vertical::Glideslope) || on(Lateral::Localizer),
            "a glide slope is armed with its localizer",
        ),
        (
            afcs.path_armed != Some(Vertical::Glidepath) || on(Lateral::Gps),
            "a glidepath is armed with its course",
        ),
        (
            !afcs.director
                || afcs.vertical != Vertical::Glideslope
                || afcs.lateral == Lateral::Localizer,
            "a glide slope is flown on its localizer",
        ),
        (
            !afcs.director || afcs.vertical != Vertical::Glidepath || afcs.lateral == Lateral::Gps,
            "a glidepath is flown on its course",
        ),
    ];
    rules.iter().find(|(kept, _)| !kept).map(|(_, rule)| *rule)
}

/// The rules of a state the laws have just worked with.
fn broken_rule_of_step(afcs: &Afcs, suite: &Suite) -> Option<&'static str> {
    let sensed = &suite.sensed;
    let good = sensed.servos.available && sensed.attitude.is_some() && sensed.air.is_some();
    let limits = &suite.aircraft.autopilot;
    let [low, high] = limits.pitch_deg;
    let commanded = afcs.commands.is_none_or(|asked| {
        asked.roll_deg.abs() <= limits.bank_deg && (low..=high).contains(&asked.pitch_deg)
    });
    let rules = [
        (!afcs.engaged || good, "the autopilot flies on good data"),
        (
            !afcs.engaged || !sensed.servos.disconnect_held,
            "the button takes the autopilot off",
        ),
        (
            afcs.director == afcs.commands.is_some(),
            "the director commands while it is on",
        ),
        (commanded, "commands stay within their limits"),
        (
            !afcs.director || sensed.attitude.is_some(),
            "a director has an attitude",
        ),
    ];
    rules.iter().find(|(kept, _)| !kept).map(|(_, rule)| *rule)
}

/// The states found so far, with the way to each.
#[derive(Default)]
struct Search {
    found: BTreeMap<Key, (Afcs, String)>,
    open: VecDeque<Key>,
    wrong: Vec<String>,
}

impl Search {
    fn add(&mut self, afcs: &Afcs, way: impl Fn() -> String, broken: Option<&str>) {
        if let Some(rule) = broken {
            self.wrong
                .push(format!("{rule}: {} -> {}", way(), modes(afcs)));
        }
        let key = key_of(afcs);
        if let Entry::Vacant(place) = self.found.entry(key) {
            place.insert((afcs.clone(), way()));
            self.open.push_back(key);
        }
    }
}

/// From every state, every key and one step in each of the surroundings.
fn explore(worlds: &[Suite]) -> Search {
    let mut search = Search::default();
    search.add(&Afcs::default(), String::new, None);
    while let Some(key) = search.open.pop_front() {
        let (afcs, way) = search.found[&key].clone();
        for (place, suite) in worlds.iter().enumerate() {
            let situation = suite.situation();
            let mut selections = suite.selections;
            let mut stepped = afcs.clone();
            stepped.step(&situation, &mut selections, STEP_S);
            let broken = broken_rule(&stepped).or_else(|| broken_rule_of_step(&stepped, suite));
            search.add(&stepped, || format!("{way} @{place}"), broken);
            for key in KEYS {
                let mut pressed = stepped.clone();
                if pressed.press(key, &situation).is_ok() {
                    let broken = broken_rule(&pressed);
                    search.add(&pressed, || format!("{way} @{place} {key:?}"), broken);
                }
            }
        }
        if search.wrong.len() > 5 {
            break;
        }
    }
    search
}

#[test]
fn no_way_leads_to_a_state_that_breaks_a_rule() {
    let worlds: Vec<Suite> = surroundings().iter().flat_map(losses).collect();
    let search = explore(&worlds);
    assert!(search.wrong.is_empty(), "{:#?}", search.wrong);
    for mode in [
        Lateral::Roll,
        Lateral::Heading,
        Lateral::Track,
        Lateral::Gps,
        Lateral::Vor,
        Lateral::Localizer,
        Lateral::BackCourse,
        Lateral::Level,
        Lateral::Takeoff,
        Lateral::GoAround,
    ] {
        let reached = search.found.values().any(|(afcs, _)| afcs.lateral == mode);
        assert!(reached, "{mode:?} was never reached");
    }
    for mode in [
        Vertical::Pitch,
        Vertical::SelectedCapture,
        Vertical::ProfileCapture,
        Vertical::Altitude,
        Vertical::VerticalSpeed,
        Vertical::Airspeed,
        Vertical::Profile,
        Vertical::Glidepath,
        Vertical::Glideslope,
        Vertical::Level,
        Vertical::Takeoff,
        Vertical::GoAround,
    ] {
        let reached = search.found.values().any(|(afcs, _)| afcs.vertical == mode);
        assert!(reached, "{mode:?} was never reached");
    }
    can_be_left(&search, &worlds[0]);
}

/// From every state the button takes the autopilot off, the level key levels, and two keys
/// lead to a plain heading and altitude.
fn can_be_left(search: &Search, good: &Suite) {
    let situation = good.situation();
    for (afcs, way) in search.found.values() {
        let mut off = afcs.clone();
        off.press(AfcsKey::Disconnect, &situation).ok();
        assert!(!off.engaged, "the button after {way}");
        let mut level = afcs.clone();
        level.press(AfcsKey::Level, &situation).ok();
        let toggled = afcs.engaged && afcs.lateral == Lateral::Level;
        assert!(level.engaged, "level after {way}");
        assert_eq!(
            level.lateral == Lateral::Level,
            !toggled,
            "level after {way}"
        );
        let mut plain = level;
        plain.press(AfcsKey::Heading, &situation).ok();
        plain.press(AfcsKey::Altitude, &situation).ok();
        assert_eq!(
            (plain.lateral, plain.vertical),
            (Lateral::Heading, Vertical::Altitude),
            "heading and altitude after {way}"
        );
    }
}
