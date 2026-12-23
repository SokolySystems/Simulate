//! What a typed value means once it is entered.

use sim3x_avionics::command::{Command, RadioCommand, Select, Setting, TunerId, VnavCommand};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{AltitudeLimit, NavDb, NavPoint};
use sim3x_avionics::suite::Suite;
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanEdit, Transition, UserCommand};
use sim3x_avionics::suite::load::LoadCommand;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::track::TrackCommand;
use sim3x_avionics::suite::proximity::ProximityCommand;
use sim3x_avionics::suite::radios::UserFrequencyCommand;
use sim3x_avionics::suite::settings::{NextWaypointAlarm, TrackInterval, TrackVector};
use sim3x_avionics::suite::vnav::VnavProfile;

use super::super::act::{
    Act, Entry, Found, NumberFor, Pad, PlaceFor, PointFor, PointWindow, Popup, TextFor,
};
use super::super::pfd::HPA_PER_INHG;
use super::super::planning::Worked;
use super::super::style::LB_PER_KG;
use super::place;

/// The points that start with what has been typed, the nearest first: exact names before
/// longer ones, stored waypoints among them.
pub(crate) fn matches(typed: &str, suite: &Suite, db: &dyn NavDb) -> Vec<NavPoint> {
    if typed.is_empty() {
        return Vec::new();
    }
    let near = suite
        .sensed
        .gps
        .map_or_else(|| LatLon::new(0.0, 0.0), |fix| fix.at);
    let mut found = db.named(typed, near);
    let user = &suite.fms.user_points;
    found.extend(user.iter().filter(|p| p.ident == typed).cloned());
    let longer = db.starting_with(typed, near, 6);
    found.extend(longer.into_iter().filter(|p| p.ident != typed));
    found.extend(
        user.iter()
            .filter(|p| p.ident != typed && p.ident.starts_with(typed))
            .cloned(),
    );
    found
}

/// The value typed, or why it is none.
fn number(typed: &str) -> Result<f64, &'static str> {
    typed.parse().map_err(|_| "Enter a value")
}

fn compass(typed: &str) -> Result<f64, &'static str> {
    let deg = number(typed)?;
    if (0.0..=360.0).contains(&deg) {
        Ok(deg)
    } else {
        Err("Enter 001 to 360")
    }
}

/// The frequency typed: `1265` is 126.5 MHz.
pub(super) fn khz(typed: &str) -> Option<u32> {
    let padded = format!("{typed:0<6}");
    padded.get(..6)?.parse().ok()
}

/// What entering `pad` does.
pub(super) fn of(pad: &Pad, suite: &Suite, db: &dyn NavDb) -> Result<Act, &'static str> {
    let typed = pad.typed.as_str();
    let select = |select| Ok(Act::SendClose(Command::Select(select)));
    match &pad.entry {
        Entry::Heading => select(Select::Heading(compass(typed)?)),
        Entry::Course => select(Select::Course(compass(typed)?)),
        Entry::Obs => {
            let hold = PlanCommand::Obs(Some(compass(typed)?));
            Ok(Act::SendClose(Command::Plan(hold)))
        }
        Entry::Altitude => {
            let ft = number(typed)?;
            if !(-1_000.0..=50_000.0).contains(&ft) {
                return Err("Enter -1000 to 50000");
            }
            select(Select::Altitude(ft))
        }
        Entry::Minimums if typed.is_empty() => select(Select::Minimums(None)),
        Entry::Minimums => select(Select::Minimums(Some(number(typed)?))),
        Entry::Baro => {
            let value = number(typed)?;
            let (inhg, reach) = if suite.settings.units.pressure.is_metric() {
                (value / HPA_PER_INHG, "Enter 932 to 1066")
            } else {
                (value / 100.0, "Enter 27.50 to 31.50")
            };
            if !(27.5..=31.5).contains(&inhg) {
                return Err(reach);
            }
            select(Select::Baro(inhg))
        }
        Entry::Code => {
            let code = u16::from_str_radix(typed, 8).map_err(|_| "Enter four digits 0 to 7")?;
            if typed.len() != 4 {
                return Err("Enter four digits 0 to 7");
            }
            Ok(Act::SendClose(Command::Radio(RadioCommand::Code(code))))
        }
        Entry::Frequency(id) => tuned(*id, typed, suite),
        Entry::OwnFrequency(index, band) => super::radio::own(*index, *band, typed),
        Entry::Number(what) => measured(*what, typed, suite),
        Entry::Point(what) => identified(typed, *what, suite, db),
        Entry::Text(what) => lettered(what, (typed, pad.worked), suite, db),
        Entry::Place(what) => {
            let at = place::meant(typed)?;
            match what {
                PlaceFor::Direct => {
                    let point = Box::new(place::unnamed(at, db));
                    Ok(Act::Take(PointFor::Direct, point))
                }
                PlaceFor::User(ident) => changed(ident, suite, |point| point.at = at),
            }
        }
        Entry::UserAltitude(ident) => {
            let ft = match typed {
                "" => None,
                typed => Some(number(typed)?),
            };
            if ft.is_some_and(|ft| !(-1_500.0..=60_000.0).contains(&ft)) {
                return Err("Enter -1500 to 60000");
            }
            changed(ident, suite, |point| point.elevation_ft = ft)
        }
    }
}

/// The waypoint an identifier means. Which of several of the same name is for the pilot
/// to say.
fn identified(
    typed: &str,
    what: PointFor,
    suite: &Suite,
    db: &dyn NavDb,
) -> Result<Act, &'static str> {
    let mut found = matches(typed, suite, db);
    found.retain(|point| what.takes(point));
    let ident = found.into_iter().next().ok_or("No matches found")?.ident;
    let alike = matches(&ident, suite, db).into_iter();
    let mut same = alike.filter(|point| point.ident == ident && what.takes(point));
    match (same.next(), same.next()) {
        (Some(only), None) => Ok(Act::Take(what, Box::new(only))),
        (first, second) => {
            let points = first.into_iter().chain(second).chain(same).collect();
            Ok(choose("Duplicates Found", what, points))
        }
    }
}

/// Lets the pilot choose among `points`.
fn choose(title: &'static str, what: PointFor, points: Vec<NavPoint>) -> Act {
    Act::Instead(Popup::Point(PointWindow::Found(Box::new(Found {
        title,
        what,
        points,
    }))))
}

fn tuned(id: TunerId, typed: &str, suite: &Suite) -> Result<Act, &'static str> {
    let band = suite.radios.tuner(id).map(|tuner| tuner.band);
    let khz = khz(typed)
        .filter(|khz| band.is_some_and(|band| band.tunes(*khz)))
        .ok_or("Invalid frequency")?;
    Ok(Act::SendClose(Command::Radio(RadioCommand::Standby(
        id, khz,
    ))))
}

/// Changes the plan being worked on and closes the keypad.
fn edited(edit: PlanEdit) -> Act {
    Act::All(vec![Act::Edit(edit), Act::Close])
}

fn measured(what: NumberFor, typed: &str, suite: &Suite) -> Result<Act, &'static str> {
    let value = number(typed)?;
    let engine = |command| Ok(Act::SendClose(Command::Engine(command)));
    let plan = |command| Ok(Act::SendClose(Command::Plan(command)));
    let load = |command| Ok(Act::SendClose(Command::Load(command)));
    let edit = |edit| Ok(edited(edit));
    match what {
        NumberFor::FuelRemaining => engine(EngineCommand::FuelRemaining(value)),
        NumberFor::FuelUsed => engine(EngineCommand::FuelUsed(value)),
        NumberFor::ActualFuel => {
            let estimated = suite.engine.fuel_estimated_gal();
            if !(estimated * 0.5..=estimated * 2.0).contains(&value) {
                return Err("Too far from the estimate");
            }
            engine(EngineCommand::CalibrateFlow(value))
        }
        NumberFor::Station(index) => {
            let pounds = if suite.settings.units.kilograms {
                value * LB_PER_KG
            } else {
                value
            };
            load(LoadCommand::Station(index, pounds))
        }
        NumberFor::LoadedFuel => load(LoadCommand::Fuel(value)),
        NumberFor::ProximityRadius(index) => {
            if !(0.1..=99.9).contains(&value) {
                return Err("Enter 0.1 to 99.9");
            }
            let radius = ProximityCommand::Radius(index, value);
            Ok(Act::SendClose(Command::Proximity(radius)))
        }
        NumberFor::TrackEvery | NumberFor::VectorLength => track(what, value, suite),
        NumberFor::LimitAt(index) => edit(PlanEdit::Limit(index, Some(AltitudeLimit::At(value)))),
        NumberFor::PlanFuel => edit(PlanEdit::Fuel(Some(value))),
        NumberFor::PlanSpeed => edit(PlanEdit::Speed(Some(value))),
        NumberFor::RunwayLength => {
            let mut nearest = suite.settings.nearest;
            nearest.criteria.runway_ft = value;
            Ok(Act::SendClose(Command::Set(Setting::Nearest(nearest))))
        }
        NumberFor::TransitionDistance => {
            plan(PlanCommand::SetTransition(Transition::Distance(value)))
        }
        NumberFor::DirectCourse => {
            let point = suite.fms.leg.as_ref().map(|leg| leg.to.point.clone());
            let point = point.ok_or("No direct-to waypoint")?;
            plan(PlanCommand::DirectTo(
                Box::new(point),
                Some(compass(typed)?),
            ))
        }
        NumberFor::VnavAltitude | NumberFor::VnavRate | NumberFor::VnavBefore => {
            Ok(profile(what, value, suite)?)
        }
        NumberFor::FlowAdjustment if (-50.0..=100.0).contains(&value) => {
            engine(EngineCommand::AdjustFlow(value / 100.0))
        }
        NumberFor::FlowAdjustment => Err("Enter -50 to 100"),
        NumberFor::ArrivalAlarm
        | NumberFor::WaypointDistance
        | NumberFor::TankInterval
        | NumberFor::TankFuel => {
            let mut alarms = suite.settings.alarms;
            match what {
                NumberFor::ArrivalAlarm => alarms.arrival_nm = Some(value),
                NumberFor::WaypointDistance => {
                    alarms.next_waypoint = NextWaypointAlarm::Distance(value);
                }
                NumberFor::TankFuel => alarms.fuel_tank_gal = Some(value.max(0.1)),
                _ => alarms.fuel_tank_min = Some(value.clamp(1.0, 300.0) as u16),
            }
            Ok(Act::SendClose(Command::Set(Setting::Alarms(alarms))))
        }
    }
}

/// The track log or the track vector with its distance changed.
fn track(what: NumberFor, value: f64, suite: &Suite) -> Result<Act, &'static str> {
    if !(0.01..=99.99).contains(&value) {
        return Err("Enter 0.01 to 99.99");
    }
    let mut track = suite.settings.track;
    if what == NumberFor::TrackEvery {
        track.interval = TrackInterval::Distance(value);
    } else {
        track.vector = TrackVector::Distance(value);
    }
    Ok(Act::SendClose(Command::Set(Setting::Track(track))))
}

/// The descent with one of its values changed.
fn profile(what: NumberFor, value: f64, suite: &Suite) -> Result<Act, &'static str> {
    let last = suite.fms.plan.points.last();
    let waypoint = last.map(|p| p.point.ident.clone());
    let start = VnavProfile {
        waypoint: waypoint.ok_or("No active flight plan")?,
        rate_fpm: 500.0,
        altitude_ft: 1_000.0,
        above_waypoint: true,
        before_nm: 5.0,
    };
    let mut profile = suite.vnav.profile.clone().unwrap_or(start);
    match what {
        NumberFor::VnavAltitude => profile.altitude_ft = value,
        NumberFor::VnavRate => profile.rate_fpm = value.clamp(100.0, 2_000.0),
        // Before or after the waypoint stays as it was chosen.
        _ => profile.before_nm = value.copysign(profile.before_nm),
    }
    Ok(Act::SendClose(Command::Vnav(VnavCommand::Set(Some(
        profile,
    )))))
}

fn lettered(
    what: &TextFor,
    (typed, worked): (&str, Worked),
    suite: &Suite,
    db: &dyn NavDb,
) -> Result<Act, &'static str> {
    let typed = typed.trim();
    if *what == TextFor::FlightId {
        return flight_id(typed);
    }
    if typed.is_empty() {
        return Err("Enter a name");
    }
    match what {
        TextFor::FlightId => flight_id(typed),
        TextFor::FrequencyName(index) => {
            let name = UserFrequencyCommand::Name(*index, typed.to_owned());
            Ok(Act::SendClose(Command::Radio(RadioCommand::User(name))))
        }
        TextFor::PlanName => Ok(edited(PlanEdit::Name(Some(typed.to_owned())))),
        TextFor::UserName(old) => renamed(old, typed, suite),
        TextFor::TrackName(index) => {
            let rename = TrackCommand::Rename(*index, typed.to_owned());
            Ok(Act::SendClose(Command::Log(LogCommand::Track(rename))))
        }
        TextFor::SearchName(what) => found_by_name(typed, (false, *what), suite, db),
        TextFor::SearchCity(what) => found_by_name(typed, (true, *what), suite, db),
        TextFor::Airway(index) => airway(typed, *index, worked.plan(suite), db),
    }
}

/// The flight identification typed; none takes it away.
fn flight_id(typed: &str) -> Result<Act, &'static str> {
    if typed.contains(' ') {
        return Err("Enter letters and figures");
    }
    let id = RadioCommand::FlightId(typed.to_owned());
    Ok(Act::SendClose(Command::Radio(id)))
}

/// Changes a stored waypoint and closes the keypad.
fn changed(
    ident: &str,
    suite: &Suite,
    change: impl FnOnce(&mut NavPoint),
) -> Result<Act, &'static str> {
    let found = suite.fms.user_points.iter().find(|p| p.ident == ident);
    let mut point = found.cloned().ok_or("No such waypoint")?;
    change(&mut point);
    let change = UserCommand::Change(ident.to_owned(), Box::new(point));
    Ok(Act::SendClose(Command::Plan(PlanCommand::User(change))))
}

/// Gives a stored waypoint another name; its window goes on with the waypoint.
fn renamed(old: &str, typed: &str, suite: &Suite) -> Result<Act, &'static str> {
    let taken = |name: &str| suite.fms.user_points.iter().any(|p| p.ident == name);
    if typed != old && taken(typed) {
        return Err("Waypoint already exists");
    }
    let change = changed(old, suite, |point| typed.clone_into(&mut point.ident))?;
    let window = Popup::Point(PointWindow::User(typed.to_owned()));
    Ok(Act::All(vec![change, Act::Instead(window)]))
}

fn found_by_name(
    typed: &str,
    (city, what): (bool, PointFor),
    suite: &Suite,
    db: &dyn NavDb,
) -> Result<Act, &'static str> {
    let near = suite.sensed.gps.ok_or("No position")?.at;
    let mut found = db.searching(typed, city, near, 20);
    found.retain(|point| what.takes(point));
    if found.is_empty() {
        return Err("No matches found");
    }
    Ok(choose("Search Results", what, found))
}

/// The points an airway joined at a point of the plan can be left at.
fn airway(
    route: &str,
    index: usize,
    plan: Option<&FlightPlan>,
    db: &dyn NavDb,
) -> Result<Act, &'static str> {
    let points = plan.map(|plan| &plan.points).ok_or("No flight plan")?;
    let entry = points.get(index).ok_or("No entry point")?;
    let points = db.airway_through(route, &entry.point.ident);
    if points.is_empty() {
        return Err("Airway does not pass the entry");
    }
    let options = points
        .into_iter()
        .filter(|point| point.ident != entry.point.ident)
        .map(|point| {
            let load = PlanEdit::InsertAirway {
                index,
                route: route.to_owned(),
                exit: point.ident.clone(),
            };
            (point.ident, Act::All(vec![Act::Edit(load), Act::CloseAll]))
        })
        .collect();
    Ok(Act::Instead(Popup::Choices(Box::new(
        super::super::act::Choices {
            title: format!("{route} Exit"),
            options,
            chosen: None,
        },
    ))))
}
