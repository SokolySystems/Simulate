//! The values of the data fields.

use sim3x_avionics::Suite;
use sim3x_avionics::calendar::Date;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::sensed::Metar;
use sim3x_avionics::suite::fms::GpsGuidance;
use sim3x_avionics::suite::settings::{
    DataField, FlightField, FuelField, PlaceField, PlanField, TimeFormat,
};
use sim3x_avionics::sun::rise_and_set;

use super::style::{compass, distance};

/// A value as it is lettered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) text: String,
    pub(crate) unit: &'static str,
}

/// The time of day, and which clock it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) label: &'static str,
    pub(crate) text: String,
}

fn known(value: Option<f64>, unit: &'static str, write: impl Fn(f64) -> String) -> Shown {
    Shown {
        text: value.map_or_else(|| "___".to_owned(), write),
        unit,
    }
}

/// A magnetic direction, marked so.
fn direction(value: Option<f64>) -> Shown {
    known(value, "M", |deg| format!("{}°", compass(deg)))
}

/// A true direction turned to the north the pilot steers by.
pub(crate) fn to_magnetic(suite: &Suite, true_deg: f64) -> f64 {
    wrap_360(true_deg - suite.flight.variation_deg)
}

/// A true direction as the pilot reads it: `112°M`.
pub(crate) fn magnetic(suite: &Suite, true_deg: f64) -> String {
    format!("{}°M", compass(to_magnetic(suite, true_deg)))
}

/// A frequency as it is published, and its unit: beacons in kilohertz, navigation
/// stations and radios in megahertz.
pub(crate) fn frequency(khz: u32) -> (String, &'static str) {
    let mhz = f64::from(khz) / 1_000.0;
    if khz < 2_000 {
        (khz.to_string(), "KHZ")
    } else if khz < 118_000 {
        (format!("{mhz:.2}"), "MHZ")
    } else {
        (format!("{mhz:.3}"), "MHZ")
    }
}

fn whole(value: f64) -> String {
    let text = format!("{value:.0}");
    // What is rounded away leaves no sign.
    if text == "-0" { "0".to_owned() } else { text }
}

/// Hours and minutes, or minutes and seconds below an hour.
pub(crate) fn enroute(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    if total >= 3_600 {
        format!("{}+{:02}", total / 3_600, total / 60 % 60)
    } else {
        format!("{:02}:{:02}", total / 60, total % 60)
    }
}

/// Minutes and seconds, however many.
fn minutes(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// The local time's offset from universal time, seconds.
pub(crate) fn offset_s(suite: &Suite) -> f64 {
    if let Some(minutes) = suite.settings.time.offset_min {
        return f64::from(minutes) * 60.0;
    }
    // A time zone is fifteen degrees of longitude. The clock does not jump when the
    // position is lost.
    let lon = suite.receiver.last_at.map_or(0.0, |at| at.lon_deg);
    (lon / 15.0).round() * 3_600.0
}

/// `utc_s` as the pilot has set the clock up.
pub(crate) fn time_of_day(suite: &Suite, utc_s: f64) -> Clock {
    let format = suite.settings.time.format;
    let local = format != TimeFormat::Utc;
    let at = if local {
        utc_s + offset_s(suite)
    } else {
        utc_s
    };
    let day = at.rem_euclid(86_400.0) as u64;
    let (hour, minute) = (day / 3_600, day / 60 % 60);
    let text = match format {
        TimeFormat::Twelve => {
            let half = if hour < 12 { "AM" } else { "PM" };
            let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
            format!("{twelve}:{minute:02}{half}")
        }
        _ => format!("{hour:02}:{minute:02}"),
    };
    Clock {
        label: if local { "LCL" } else { "UTC" },
        text,
    }
}

/// The day at `unix_s`, as `07-MAR-19`.
pub(crate) fn dated(unix_s: f64) -> String {
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let Date { year, month, day } = Date::of(unix_s);
    let named = usize::from(month).checked_sub(1);
    let month = named.and_then(|index| MONTHS.get(index)).unwrap_or(&"");
    format!("{day:02}-{month}-{:02}", year.rem_euclid(100))
}

/// The day at `utc_s` by the pilot's clock.
pub(crate) fn day(suite: &Suite, utc_s: f64) -> String {
    let universal = suite.settings.time.format == TimeFormat::Utc;
    dated(utc_s + if universal { 0.0 } else { offset_s(suite) })
}

/// The present time.
pub(crate) fn clock(suite: &Suite) -> Clock {
    suite.sensed.utc_s.map_or_else(
        || Clock {
            label: "UTC",
            text: "__:__".to_owned(),
        },
        |utc| time_of_day(suite, utc),
    )
}

/// The value of `field` now.
pub(crate) fn value(suite: &Suite, field: DataField) -> Shown {
    match field {
        DataField::Plan(field) => plan(suite, field),
        DataField::Flight(field) => flight(suite, field),
        DataField::Fuel(field) => fuel(suite, field),
        DataField::Place(field) => place(suite, field),
    }
}

/// Distance and time to where the flight ends.
pub(crate) fn to_destination(suite: &Suite) -> Option<(f64, Option<f64>)> {
    let ground_speed = suite.sensed.gps?.ground_speed_kt;
    let landing = suite.fms.landing()?;
    suite.fms.cumulative(ground_speed).get(landing).copied()
}

fn plan(suite: &Suite, field: PlanField) -> Shown {
    let guidance = suite.fms.guidance;
    let from = |get: fn(&GpsGuidance) -> f64| guidance.as_ref().map(get);
    let toward = |true_deg: Option<f64>| direction(true_deg.map(|deg| to_magnetic(suite, deg)));
    let destination = to_destination(suite);
    let arrival = |ete: Option<f64>| {
        let at = suite.sensed.utc_s.zip(ete).map(|(now, ete)| now + ete);
        known(at, "", |at| time_of_day(suite, at).text)
    };
    let path = suite.vnav.path;
    match field {
        PlanField::Bearing => toward(from(|g| g.bearing_deg)),
        PlanField::Distance => known(from(|g| g.distance_nm), "NM", distance),
        PlanField::DistanceToDestination => known(destination.map(|(nm, _)| nm), "NM", distance),
        PlanField::DesiredTrack => toward(from(|g| g.course_deg)),
        PlanField::CourseToSteer => toward(guidance.map(|g| steer(&g))),
        PlanField::ArrivalTime => arrival(guidance.and_then(|g| g.ete_s)),
        PlanField::ArrivalAtDestination => arrival(destination.and_then(|(_, s)| s)),
        PlanField::TimeEnroute => known(guidance.and_then(|g| g.ete_s), "", enroute),
        PlanField::TimeToDestination => known(destination.and_then(|(_, s)| s), "", enroute),
        PlanField::TimeToProfile => known(path.and_then(|p| p.to_descent_s), "", enroute),
        PlanField::RequiredVerticalSpeed => known(path.map(|p| p.required_fpm), "FPM", |fpm| {
            whole((fpm / 10.0).round() * 10.0)
        }),
        PlanField::RouteSafeAltitude => known(suite.safe.route_ft, "FT", whole),
        PlanField::Waypoint => Shown {
            text: suite
                .fms
                .leg
                .as_ref()
                .map_or_else(|| "____".to_owned(), |leg| leg.to.point.ident.clone()),
            unit: "",
        },
        PlanField::CrossTrack => {
            let side = match guidance {
                Some(g) if g.across_nm > 0.005 => "NM R",
                Some(g) if g.across_nm < -0.005 => "NM L",
                _ => "NM",
            };
            known(from(|g| g.across_nm.abs()), side, |nm| format!("{nm:.2}"))
        }
    }
}

/// The course that meets the leg again half way to its end.
fn steer(guidance: &GpsGuidance) -> f64 {
    let ahead = (guidance.distance_nm / 2.0).max(0.5);
    let correction = guidance.across_nm.atan2(ahead).to_degrees();
    wrap_360(guidance.course_deg - correction)
}

/// The temperature in the pilot's unit.
pub(crate) fn temperature(suite: &Suite, celsius: Option<f64>) -> Shown {
    if suite.settings.units.fahrenheit {
        known(celsius, "°F", |c| whole(c * 1.8 + 32.0))
    } else {
        known(celsius, "°C", whole)
    }
}

/// Speed of sound at a temperature, knots.
fn sound_kt(celsius: f64) -> f64 {
    38.967_85 * (celsius + 273.15).max(1.0).sqrt()
}

fn flight(suite: &Suite, field: FlightField) -> Shown {
    let (air, fix) = (suite.sensed.air, suite.sensed.gps);
    let oat = air.and_then(|a| a.oat_c);
    let mach = suite
        .flight
        .tas_kt
        .zip(oat)
        .map(|(tas, oat)| tas / sound_kt(oat));
    let climb = air.zip(fix).and_then(|(air, fix)| {
        (fix.ground_speed_kt > 20.0).then(|| air.vs_fpm / (fix.ground_speed_kt / 60.0))
    });
    match field {
        FlightField::AboveGround => known(suite.flight.above_ground_ft, "FT", whole),
        FlightField::ClimbPerMile => known(climb, "FT/NM", whole),
        FlightField::ClimbPercent => {
            let percent = climb.map(|ft| ft / sim3x_avionics::earth::FEET_PER_NM * 100.0);
            known(percent, "%", |p| format!("{p:.1}"))
        }
        FlightField::DensityAltitude => known(suite.flight.density_alt_ft, "FT", whole),
        FlightField::FlightLevel => known(air.map(|a| a.pressure_alt_ft / 100.0), "", |level| {
            format!("FL{:03.0}", level.max(0.0))
        }),
        FlightField::Load => known(suite.sensed.attitude.map(|a| a.normal_g), "G", |g| {
            format!("{g:+.1}")
        }),
        FlightField::GpsAltitude => known(fix.map(|f| f.altitude_ft), "FT", whole),
        FlightField::GlideRatio => {
            let ratio = climb
                .filter(|ft| *ft < -20.0)
                .map(|ft| -sim3x_avionics::earth::FEET_PER_NM / ft);
            known(ratio, ":1", |r| format!("{:.0}", r.min(999.0)))
        }
        FlightField::GroundSpeed => known(fix.map(|f| f.ground_speed_kt), "KT", whole),
        FlightField::StandardDeviation => {
            let standard = air.map(|a| 15.0 - a.pressure_alt_ft * 0.001_981_2);
            known(oat.zip(standard).map(|(oat, isa)| oat - isa), "°C", |d| {
                format!("{d:+.0}")
            })
        }
        FlightField::Mach => known(mach, "M", |m| format!("{m:.2}")),
        FlightField::AirTemperature => temperature(suite, oat),
        FlightField::RamTemperature => {
            // Air stopped by the probe is warmer by the square of the Mach number.
            let ram = oat.zip(mach);
            let ram = ram.map(|(oat, m)| (oat + 273.15) * (1.0 + 0.2 * m * m) - 273.15);
            temperature(suite, ram)
        }
        FlightField::Track => direction(suite.flight.track_deg),
        FlightField::VerticalSpeed => known(fix.map(|f| f.vertical_fpm), "FPM", |fpm| {
            whole((fpm / 10.0).round() * 10.0 + 0.0)
        }),
    }
}

fn fuel(suite: &Suite, field: FuelField) -> Shown {
    let sensors = &suite.sensed.engine;
    let engine = &suite.engine;
    let flow = engine.flow_gph(sensors);
    let speed = suite.sensed.gps.map(|fix| fix.ground_speed_kt);
    let tenth = |gal: f64| format!("{gal:.1}");
    match field {
        FuelField::Economy => {
            let economy = speed
                .zip(flow)
                .filter(|(_, flow)| *flow > 0.5)
                .map(|(kt, flow)| kt / flow);
            known(economy, "NM/G", tenth)
        }
        FuelField::Endurance => {
            let left = engine.endurance_h(sensors).map(|h| h * 3_600.0);
            known(left, "", enroute)
        }
        FuelField::OverDestination => {
            let burnt = to_destination(suite)
                .and_then(|(_, s)| s)
                .zip(flow)
                .map(|(s, flow)| s / 3_600.0 * flow);
            known(
                burnt.map(|gal| engine.fuel_remaining_gal - gal),
                "GAL",
                tenth,
            )
        }
        FuelField::FlightTime => known(Some(suite.timers.flight_s), "", enroute),
        FuelField::Flow => known(flow, "GPH", tenth),
        FuelField::Remaining => known(engine.fuel_remaining(), "GAL", tenth),
        FuelField::Used => known(Some(engine.fuel_used_gal), "GAL", tenth),
        FuelField::TankTimer => known(Some(suite.tanks.elapsed_s), "", minutes),
    }
}

/// The nearest station whose report gives a value.
fn reported(suite: &Suite, given: impl Fn(&Metar) -> bool) -> Option<&Metar> {
    let here = suite.sensed.gps?.at;
    let weather = suite.sensed.weather.as_ref()?;
    let given = weather.metars.iter().filter(|metar| given(metar));
    given.min_by(|a, b| {
        let reach = |metar: &Metar| metar.at.distance_nm(here);
        reach(a).total_cmp(&reach(b))
    })
}

/// A value of the nearest report that has it.
fn reported_value(suite: &Suite, value: fn(&Metar) -> Option<f64>) -> Option<f64> {
    reported(suite, |metar| value(metar).is_some()).and_then(value)
}

/// Relative humidity from the temperature and the dew point, percent.
fn humidity(metar: &Metar) -> Option<f64> {
    // Magnus's formula for the pressure of water vapour over water.
    let vapour = |celsius: f64| (17.625 * celsius / (243.04 + celsius)).exp();
    let (air, dew) = metar.temperature_c.zip(metar.dewpoint_c)?;
    Some((vapour(dew) / vapour(air) * 100.0).min(100.0))
}

/// When the sun rises or sets here today, by the pilot's clock.
fn sun(suite: &Suite, choose: fn([f64; 2]) -> f64) -> Shown {
    let here = suite.sensed.gps.map(|fix| fix.at);
    let times = here
        .zip(suite.sensed.utc_s)
        .and_then(|(at, now)| rise_and_set(at, now));
    known(times.map(choose), "", |at| time_of_day(suite, at).text)
}

fn place(suite: &Suite, field: PlaceField) -> Shown {
    match field {
        PlaceField::Local => known(suite.sensed.utc_s, "", |utc| {
            let day = (utc + offset_s(suite)).rem_euclid(86_400.0) as u64;
            format!("{:02}:{:02}", day / 3_600, day / 60 % 60)
        }),
        PlaceField::Universal => known(suite.sensed.utc_s, "", |utc| {
            let day = utc.rem_euclid(86_400.0) as u64;
            format!("{:02}:{:02}", day / 3_600, day / 60 % 60)
        }),
        PlaceField::SafeAltitude => known(suite.safe.around_ft, "FT", whole),
        PlaceField::ReportedAltimeter => {
            let inhg = reported_value(suite, |metar| metar.altimeter_inhg);
            known(inhg, "IN", |inhg| format!("{inhg:.2}"))
        }
        PlaceField::ReportedWind => {
            let wind = reported(suite, |_| true).map(|metar| {
                let from = metar
                    .wind_deg
                    .map_or_else(|| "VRB".to_owned(), |deg| format!("{deg:03.0}°"));
                format!("{from}/{:.0}", metar.wind_kt)
            });
            Shown {
                text: wind.unwrap_or_else(|| "___".to_owned()),
                unit: "KT",
            }
        }
        PlaceField::ReportedDewPoint => {
            temperature(suite, reported_value(suite, |metar| metar.dewpoint_c))
        }
        PlaceField::ReportedHumidity => known(reported_value(suite, humidity), "%", whole),
        PlaceField::ReportedTemperature => {
            temperature(suite, reported_value(suite, |metar| metar.temperature_c))
        }
        PlaceField::Sunrise => sun(suite, |[rise, _]| rise),
        PlaceField::Sunset => sun(suite, |[_, set]| set),
        PlaceField::Accuracy => known(suite.sensed.gps.map(|fix| fix.accuracy_ft), "FT", whole),
    }
}
