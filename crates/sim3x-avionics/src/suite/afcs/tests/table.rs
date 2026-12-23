//! The transitions the pilot's guide gives for the director and the autopilot, one row each:
//! from where, what happens, and what the status box shows then.
//!
//! A row reads as the box does. Modes that fly stand free, armed ones in brackets, a mode
//! that lost its data is followed by `!`, and one that came by itself by `*` while it
//! flashes.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::super::{AfcsKey, AutopilotStatus, Lateral, Vertical};
use crate::command::{Command, NavCommand, RadioCommand, Select, TunerId, VnavCommand};
use crate::demo::{Flier, LOCALIZER_KHZ, VOR_KHZ, point};
use crate::navdata::PointKind;
use crate::suite::fms::{PlanCommand, PlanEdit};
use crate::suite::nav::NavSource;
use crate::suite::vnav::VnavProfile;

mod approach;
mod director;
mod failures;
mod lateral;
mod vertical;

/// One transition: the page of the guide, where it starts, what happens and what is shown.
struct Row {
    id: &'static str,
    page: u16,
    from: fn() -> Flier,
    happens: fn(&mut Flier),
    shows: &'static str,
}

const fn row(
    id: &'static str,
    page: u16,
    from: fn() -> Flier,
    happens: fn(&mut Flier),
    shows: &'static str,
) -> Row {
    Row {
        id,
        page,
        from,
        happens,
        shows,
    }
}

fn check(rows: &[Row]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let mut flier = (row.from)();
            (row.happens)(&mut flier);
            let shown = status_box(&flier);
            (shown != row.shows).then(|| {
                format!(
                    "{} (guide p. {}): {shown:?}, not {:?}",
                    row.id, row.page, row.shows
                )
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn status_box(flier: &Flier) -> String {
    let afcs = &flier.suite.afcs;
    let status = match afcs.status() {
        AutopilotStatus::Testing => "PFT",
        AutopilotStatus::Failed => "red AP",
        AutopilotStatus::NoDirector => "AFCS",
        AutopilotStatus::Disengaged => "yellow AP",
        AutopilotStatus::NoAutopilot => "crossed AP",
        AutopilotStatus::Engaged => "AP",
        AutopilotStatus::Off => "",
    };
    if !afcs.director {
        return status.to_owned();
    }
    let mut lateral = String::new();
    if let Some(armed) = afcs.lateral_armed {
        lateral += &format!("[{}] ", armed.label());
    }
    if let Some((lost, _)) = afcs.flashing.lost_lateral {
        lateral += &format!("{}! ", lost.label());
    }
    lateral += afcs.lateral.label();
    if afcs.flashing.lateral_s > 0.0 {
        lateral.push('*');
    }
    let mut vertical = String::new();
    if let Some((lost, _)) = afcs.flashing.lost_vertical {
        vertical += &format!("{}! ", lost.label());
    }
    vertical += afcs.vertical.label();
    if afcs.flashing.vertical_s > 0.0 {
        vertical.push('*');
    }
    for armed in [afcs.altitude_armed, afcs.path_armed].into_iter().flatten() {
        vertical += &format!(" [{}]", armed.label());
    }
    format!("{status} | {lateral} | {vertical}")
}

pub(super) fn press(flier: &mut Flier, keys: &[AfcsKey]) {
    for key in keys {
        flier.send(Command::Afcs(*key));
    }
}

pub(super) fn select_altitude(flier: &mut Flier, ft: f64) {
    flier.send(Command::Select(Select::Altitude(ft)));
}

fn choose(flier: &mut Flier, source: NavSource) {
    flier.send(Command::Nav(NavCommand::Source(source)));
}

fn tune(flier: &mut Flier, khz: u32) {
    flier.send(Command::Radio(RadioCommand::Active(TunerId::Nav(0), khz)));
}

/// Level at 3000 feet, with 5000 selected.
pub(super) fn cruise() -> Flier {
    let mut flier = Flier::at(270.0, 20.0, 90.0);
    select_altitude(&mut flier, 5_000.0);
    flier.fly(0.1);
    flier
}

/// Follows a plan along the course the aircraft is on, or beside it.
fn planned(mut flier: Flier) -> Flier {
    for (ident, nm) in [("ALPHA", 40.0), ("BRAVO", 5.0), ("KTST", 0.0)] {
        let point = Box::new(point(ident, PointKind::Fix, 270.0, nm));
        let insert = PlanEdit::Insert(usize::MAX, point);
        flier.send(Command::Plan(PlanCommand::Edit(insert)));
    }
    select_altitude(&mut flier, 5_000.0);
    flier.fly(0.1);
    flier
}

/// On the course of the active leg.
pub(super) fn on_course() -> Flier {
    planned(Flier::at(270.0, 20.0, 90.0))
}

/// Several miles beside it, heading for it.
pub(super) fn beside_course() -> Flier {
    planned(Flier::at(295.0, 20.0, 130.0))
}

/// South of a station on its radial, with the needle on it.
pub(super) fn on_radial() -> Flier {
    let mut flier = Flier::at(180.0, 25.0, 0.0);
    select_altitude(&mut flier, 5_000.0);
    tune(&mut flier, VOR_KHZ);
    choose(&mut flier, NavSource::Vloc(0));
    flier.fly(0.1);
    flier.send(Command::Select(Select::CentreCourse));
    flier.fly(0.1);
    flier
}

/// On the localizer below the glide slope, `nm` out, heading `heading_true`.
pub(super) fn at_localizer(course_deg: f64, nm: f64, heading_true: f64) -> Flier {
    let mut flier = Flier::at(course_deg, nm, heading_true);
    flier.altitude_ft = 2_000.0;
    select_altitude(&mut flier, 5_000.0);
    tune(&mut flier, LOCALIZER_KHZ);
    choose(&mut flier, NavSource::Vloc(0));
    flier.fly(0.1);
    flier.send(Command::Select(Select::Course(101.0)));
    flier.fly(0.1);
    flier
}

pub(super) fn on_localizer() -> Flier {
    at_localizer(270.0, 9.0, 90.0)
}

pub(super) fn load(flier: &mut Flier, key: &str) {
    flier.send(Command::Plan(PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: key.to_owned(),
        transition: Some("ALPHA".to_owned()),
        activate: false,
    }));
}

/// A descent to 2000 feet at BRAVO, `selected_ft` in the altitude window.
pub(super) fn descent(selected_ft: f64) -> Flier {
    let mut flier = Flier::at(270.0, 34.0, 90.0);
    flier.altitude_ft = 5_000.0;
    let mut flier = planned(flier);
    flier.send(Command::Vnav(VnavCommand::Set(Some(VnavProfile {
        waypoint: "BRAVO".to_owned(),
        rate_fpm: 500.0,
        altitude_ft: 2_000.0,
        above_waypoint: false,
        before_nm: 0.0,
    }))));
    select_altitude(&mut flier, selected_ft);
    flier.fly(0.2);
    press(
        &mut flier,
        &[
            AfcsKey::Autopilot,
            AfcsKey::Nav,
            AfcsKey::Altitude,
            AfcsKey::VerticalNav,
        ],
    );
    flier
}

pub(super) fn until_vertical(flier: &mut Flier, seconds: f64, mode: Vertical) {
    flier.fly_until(seconds, |f| f.suite.afcs.vertical == mode);
}

fn until_lateral(flier: &mut Flier, seconds: f64, mode: Lateral) {
    flier.fly_until(seconds, |f| f.suite.afcs.lateral == mode);
}
