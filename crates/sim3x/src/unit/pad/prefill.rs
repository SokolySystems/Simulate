//! What a keypad shows before anything is typed.

use sim3x_avionics::Suite;
use sim3x_avionics::command::TunerId;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::NavPoint;
use sim3x_avionics::suite::radios::{UserFrequency, written};
use sim3x_avionics::suite::settings::{NextWaypointAlarm, TrackInterval, TrackVector};

use super::super::act::{Entry, NumberFor, PlaceFor, TextFor};
use super::super::pfd::HPA_PER_INHG;
use super::super::planning::Worked;
use super::super::style::{LB_PER_KG, compass};
use super::place;

/// The present value of what `entry` sets, as it would be typed.
pub(super) fn present(entry: &Entry, suite: &Suite, worked: Worked) -> String {
    let selections = &suite.selections;
    match entry {
        Entry::Heading => compass(selections.heading_deg),
        Entry::Altitude => format!("{:.0}", selections.altitude_ft),
        Entry::Minimums => selections
            .minimums_ft
            .map_or_else(String::new, |ft| format!("{ft:.0}")),
        Entry::Baro if suite.settings.units.pressure.is_metric() => {
            format!("{:.0}", selections.baro_inhg * HPA_PER_INHG)
        }
        Entry::Baro => format!("{:.0}", selections.baro_inhg * 100.0),
        Entry::Course => compass(suite.nav.cdi.course_deg),
        Entry::Obs => {
            let course = suite.fms.obs_deg.or(suite.nav.cdi.course());
            course.map_or_else(String::new, compass)
        }
        Entry::Code => format!("{:04o}", suite.radios.transponder.code),
        Entry::Frequency(id) => frequency(suite, *id),
        Entry::OwnFrequency(index, band) => own(suite, *index)
            .and_then(|one| one.khz)
            .map_or_else(String::new, |khz| written(khz, *band).replace('.', "")),
        Entry::Number(number) => present_number(*number, suite, worked),
        Entry::Point(_) => String::new(),
        Entry::Text(text) => match text {
            TextFor::FlightId => suite.radios.transponder.flight_id.clone(),
            TextFor::FrequencyName(index) => {
                own(suite, *index).map_or_else(String::new, |one| one.name.clone())
            }
            TextFor::PlanName => {
                let plan = worked.plan(suite);
                plan.and_then(|plan| plan.name.clone()).unwrap_or_default()
            }
            TextFor::UserName(name) => name.to_string(),
            TextFor::TrackName(index) => {
                let track = suite.logs.track.saved.get(*index);
                track.map(|track| track.name.clone()).unwrap_or_default()
            }
            _ => String::new(),
        },
        Entry::Place(what) => {
            let here = suite.sensed.gps.map(|fix| fix.at);
            let at = match what {
                PlaceFor::Direct => here,
                PlaceFor::User(ident) => user(suite, ident).map(|point| point.at),
            };
            place::typed(at.unwrap_or(LatLon::new(0.0, 0.0)))
        }
        Entry::UserAltitude(ident) => {
            let height = user(suite, ident).and_then(|point| point.elevation_ft);
            height.map_or_else(String::new, |ft| format!("{ft:.0}"))
        }
    }
}

fn user<'a>(suite: &'a Suite, ident: &str) -> Option<&'a NavPoint> {
    let points = &suite.fms.user_points;
    points.iter().find(|point| point.ident == ident)
}

fn frequency(suite: &Suite, id: TunerId) -> String {
    suite.radios.tuner(id).map_or_else(String::new, |tuner| {
        written(tuner.standby_khz, tuner.band).replace('.', "")
    })
}

/// A frequency of the crew's own.
fn own(suite: &Suite, index: usize) -> Option<&UserFrequency> {
    suite.radios.user.get(index)
}

fn present_number(number: NumberFor, suite: &Suite, worked: Worked) -> String {
    let engine = &suite.engine;
    let tenth = |value: f64| format!("{value:.1}");
    let whole = |value: f64| format!("{value:.0}");
    let profile = suite.vnav.profile.as_ref();
    match number {
        NumberFor::FuelRemaining => engine.fuel_remaining().map_or_else(String::new, tenth),
        NumberFor::FuelUsed | NumberFor::ActualFuel => tenth(engine.fuel_used_gal),
        NumberFor::Station(index) => {
            let lb = suite.load.stations_lb.get(index).copied();
            let pounds = lb.unwrap_or(0.0);
            tenth(if suite.settings.units.kilograms {
                pounds / LB_PER_KG
            } else {
                pounds
            })
        }
        NumberFor::LoadedFuel => tenth(suite.load.fuel_gal.unwrap_or(engine.fuel_remaining_gal)),
        NumberFor::ProximityRadius(index) => {
            let kept = suite.proximity.points.get(index);
            kept.map_or_else(String::new, |kept| tenth(kept.radius_nm))
        }
        NumberFor::TrackEvery => match suite.settings.track.interval {
            TrackInterval::Distance(nm) => format!("{nm:.2}"),
            _ => String::new(),
        },
        NumberFor::VectorLength => match suite.settings.track.vector {
            TrackVector::Distance(nm) => format!("{nm:.2}"),
            _ => String::new(),
        },
        NumberFor::VnavAltitude => profile.map_or_else(String::new, |p| whole(p.altitude_ft)),
        NumberFor::VnavRate => profile.map_or_else(|| "500".to_owned(), |p| whole(p.rate_fpm)),
        NumberFor::VnavBefore => {
            profile.map_or_else(|| "5".to_owned(), |p| tenth(p.before_nm.abs()))
        }
        NumberFor::ArrivalAlarm => tenth(suite.settings.alarms.arrival_nm.unwrap_or(1.0)),
        NumberFor::TankInterval => suite
            .settings
            .alarms
            .fuel_tank_min
            .unwrap_or(30)
            .to_string(),
        NumberFor::TankFuel => tenth(suite.settings.alarms.fuel_tank_gal.unwrap_or(5.0)),
        NumberFor::FlowAdjustment => tenth((engine.flow_factor - 1.0) * 100.0),
        NumberFor::WaypointDistance => match suite.settings.alarms.next_waypoint {
            NextWaypointAlarm::Distance(nm) => tenth(nm),
            _ => String::new(),
        },
        NumberFor::PlanFuel => {
            let planned = worked.plan(suite).and_then(|plan| plan.fuel_gph);
            planned.map_or_else(String::new, tenth)
        }
        NumberFor::PlanSpeed => {
            let planned = worked.plan(suite).and_then(|plan| plan.speed_kt);
            planned.map_or_else(String::new, whole)
        }
        NumberFor::RunwayLength => whole(suite.settings.nearest.criteria.runway_ft),
        NumberFor::LimitAt(_) | NumberFor::TransitionDistance | NumberFor::DirectCourse => {
            String::new()
        }
    }
}
