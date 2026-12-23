//! From FlightGear's properties to the readings of the avionics' own sensors.

use sim3x_avionics::earth::{LatLon, wrap_180, wrap_360};
use sim3x_avionics::sensed::{
    AirData, Attitude, EngineSensors, GpsFix, NavGuidance, NavSignal, Sensed, Servos, Traffic, Yoke,
};

use crate::protocol::{Record, TRAFFIC, receiver, target};

const FEET_PER_S2_IN_G: f64 = 32.174;
/// The vertical speed is that of the pressure altitude, smoothed over this long, seconds.
const CLIMB_OVER_S: f64 = 0.6;
/// A pressure altitude that changes faster than this was put there, feet per second.
const JUMP_FT_S: f64 = 1_000.0;
/// FlightGear lets a marker's light blink; between two blinks it is still received.
const BLINK_S: f64 = 0.6;
/// Flaps of a Cessna 172 fully down, degrees.
const FULL_FLAPS_DEG: f64 = 30.0;
/// FlightGear counts the trim positive nose down.
const NOSE_UP: f64 = -1.0;
const GPS_ERROR_FT: f64 = 12.0;

/// The sensors' memory between two frames.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sensing {
    /// Pressure altitude, feet, and its rate, feet per second.
    climb: Option<[f64; 2]>,
    /// The marker last lit, and for how long it has not been, seconds.
    marker: Option<(u8, f64)>,
}

impl Sensing {
    /// What the sensors read in the frame `record` tells of, `dt_s` after the one before.
    /// `uptime_s` is how long the avionics have been on; `servos` is what those report.
    pub fn sense(&mut self, record: &Record, servos: Servos, uptime_s: f64, dt_s: f64) -> Sensed {
        let number = |path| record.number(path);
        Sensed {
            uptime_s,
            utc_s: record.word("/sim/time/gmt").and_then(unix_time),
            air: self.air(record, dt_s),
            attitude: attitude(record),
            gps: gps(record),
            engine: engine(record),
            nav: [0, 1].map(|index| nav(record, index)),
            traffic: Some((0..TRAFFIC).filter_map(|n| traffic(record, n)).collect()),
            on_ground: [
                "/gear/gear[0]/wow",
                "/gear/gear[1]/wow",
                "/gear/gear[2]/wow",
            ]
            .iter()
            .any(|wheel| record.flag(wheel)),
            marker: self.marker(record, dt_s),
            servos: Servos {
                available: number("/controls/flight/elevator").is_some(),
                ..servos
            },
            ..Sensed::default()
        }
    }

    fn air(&mut self, record: &Record, dt_s: f64) -> Option<AirData> {
        let read = || {
            let ias = "/instrumentation/airspeed-indicator/indicated-speed-kt";
            let altitude = "/instrumentation/altimeter/pressure-alt-ft";
            Some((record.number(ias)?, record.number(altitude)?))
        };
        let Some((ias_kt, pressure_alt_ft)) = read() else {
            self.climb = None;
            return None;
        };
        let mut rate = 0.0;
        if let Some([before_ft, before]) = self.climb {
            rate = before;
            let measured = (pressure_alt_ft - before_ft) / dt_s;
            if dt_s > 0.0 {
                let jumped = measured.abs() > JUMP_FT_S;
                let step = (measured - before) * (dt_s / CLIMB_OVER_S).min(1.0);
                rate = if jumped { 0.0 } else { before + step };
            }
        }
        self.climb = Some([pressure_alt_ft, rate]);
        Some(AirData {
            ias_kt: ias_kt.max(0.0),
            pressure_alt_ft,
            vs_fpm: rate * 60.0,
            oat_c: record.number("/environment/temperature-degc"),
            aoa: None,
        })
    }

    fn marker(&mut self, record: &Record, dt_s: f64) -> Option<u8> {
        let beacons = ["outer", "middle", "inner"];
        let lit = (0_u8..)
            .zip(beacons)
            .find(|(_, name)| record.flag(&format!("/instrumentation/marker-beacon/{name}")));
        self.marker = match (lit, self.marker) {
            (Some((marker, _)), _) => Some((marker, 0.0)),
            (None, Some((marker, dark_s))) if dark_s + dt_s < BLINK_S => {
                Some((marker, dark_s + dt_s))
            }
            (None, _) => None,
        };
        self.marker.map(|(marker, _)| marker)
    }
}

/// The buttons on the yoke, which FlightGear's joystick bindings set.
#[must_use]
pub fn yoke(record: &Record) -> Yoke {
    let trim = record.number("/sim3x/yoke/trim").unwrap_or_default();
    Yoke {
        disconnect: record.flag("/sim3x/yoke/disconnect"),
        trim: if trim == 0.0 { 0 } else { trim.signum() as i8 },
    }
}

fn attitude(record: &Record) -> Option<Attitude> {
    let number = |path| record.number(path);
    let across = number("/accelerations/pilot/y-accel-fps_sec");
    let down = number("/accelerations/pilot/z-accel-fps_sec");
    Some(Attitude {
        pitch_deg: number("/orientation/pitch-deg")?,
        roll_deg: number("/orientation/roll-deg")?,
        heading_deg: number("/orientation/heading-magnetic-deg").map(wrap_360),
        heading_doubtful: false,
        turn_rate_dps: number("/orientation/yaw-rate-degps").unwrap_or_default(),
        lateral_g: across.unwrap_or_default() / FEET_PER_S2_IN_G,
        normal_g: down.map_or(1.0, |down| -down / FEET_PER_S2_IN_G),
    })
}

fn at(record: &Record, latitude: &str, longitude: &str) -> Option<LatLon> {
    Some(LatLon::new(
        record.number(latitude)?,
        record.number(longitude)?,
    ))
}

fn gps(record: &Record) -> Option<GpsFix> {
    let number = |path| record.number(path);
    Some(GpsFix {
        at: at(record, "/position/latitude-deg", "/position/longitude-deg")?,
        altitude_ft: number("/position/altitude-ft")?,
        ground_speed_kt: number("/velocities/groundspeed-kt")?.max(0.0),
        track_deg: wrap_360(number("/orientation/track-deg")?),
        vertical_fpm: number("/velocities/vertical-speed-fps")? * 60.0,
        accuracy_ft: GPS_ERROR_FT,
        augmented: true,
    })
}

fn engine(record: &Record) -> EngineSensors {
    let engine = |name: &str| record.number(&format!("/engines/engine[0]/{name}"));
    let tank = |n: usize| record.number(&format!("/consumables/fuel/tank[{n}]/level-gal_us"));
    let flaps = record.number("/surface-positions/flap-pos-norm");
    let trim = record.number("/controls/flight/elevator-trim");
    EngineSensors {
        rpm: engine("rpm"),
        manifold_inhg: engine("mp-osi"),
        fuel_flow_gph: engine("fuel-flow-gph"),
        fuel_psi: engine("fuel-pressure-psi"),
        oil_psi: engine("oil-pressure-psi"),
        oil_f: engine("oil-temperature-degf"),
        // It has one probe for all of them.
        cht_f: [engine("cht-degf"); 4],
        egt_f: [engine("egt-degf"); 4],
        fuel_left_gal: tank(0),
        fuel_right_gal: tank(1),
        volts: record.number("/systems/electrical/volts"),
        amps: record.number("/systems/electrical/amps"),
        flaps_deg: flaps.map(|share| share * FULL_FLAPS_DEG),
        pitch_trim: trim.map(|trim| trim * NOSE_UP),
    }
}

fn khz(mhz: f64) -> u32 {
    (mhz * 1_000.0).round() as u32
}

fn nav(record: &Record, index: usize) -> Option<NavSignal> {
    let number = |name| record.number(&receiver(index, name));
    let flag = |name| record.flag(&receiver(index, name));
    if !flag("in-range") {
        return None;
    }
    let tuned = khz(number("frequencies/selected-mhz")?);
    let radial_deg = number("radials/actual-deg")?;
    let guidance = if flag("nav-loc") {
        // For a localizer FlightGear counts both from true north.
        let course = number("radials/target-radial-deg")?;
        let variation = record.number("/environment/magnetic-variation-deg")?;
        let above = number("gs-needle-deflection-deg").filter(|_| flag("gs-in-range"));
        let right_deg = wrap_180(radial_deg - course - 180.0);
        // Behind the station there is a beam too, but none of the avionics' is flown by it.
        if right_deg.abs() > 90.0 {
            return None;
        }
        NavGuidance::Localizer {
            course_deg: wrap_360(course - variation),
            right_deg,
            up_deg: above,
        }
    } else {
        NavGuidance::Vor {
            radial_deg: wrap_360(radial_deg),
        }
    };
    let ident = record.word(&receiver(index, "nav-id")).unwrap_or_default();
    Some(NavSignal {
        khz: tuned,
        ident: ident.trim().to_owned(),
        guidance,
        dme_nm: distance(record, tuned),
    })
}

/// What the distance measuring equipment reads while it is on the frequency `tuned`.
fn distance(record: &Record, tuned: u32) -> Option<f64> {
    let on = record.number("/instrumentation/dme/frequencies/selected-mhz")?;
    let hears = record.flag("/instrumentation/dme/in-range") && khz(on) == tuned;
    record
        .number("/instrumentation/dme/indicated-distance-nm")
        .filter(|_| hears)
}

fn traffic(record: &Record, index: usize) -> Option<Traffic> {
    let number = |name| record.number(&target(index, name));
    if !record.flag(&target(index, "valid")) {
        return None;
    }
    let ground_speed_kt = number("velocities/true-airspeed-kt").unwrap_or_default();
    Some(Traffic {
        ident: record
            .word(&target(index, "callsign"))
            .map_or_else(|| format!("FG{index}"), str::to_owned),
        at: at(
            record,
            &target(index, "position/latitude-deg"),
            &target(index, "position/longitude-deg"),
        )?,
        altitude_ft: number("position/altitude-ft"),
        vs_fpm: number("velocities/vertical-speed-fps").unwrap_or_default() * 60.0,
        track_deg: number("orientation/true-heading-deg").map(wrap_360),
        ground_speed_kt,
        ..Traffic::default()
    })
}

/// Seconds since 1970 of a time written like `2026-05-04T17:20:05`.
fn unix_time(text: &str) -> Option<f64> {
    let (date, clock) = text.split_once('T')?;
    let numbers = |text: &str, mark| -> Option<Vec<i64>> {
        text.split(mark).map(|word| word.parse().ok()).collect()
    };
    let [year, month, day] = numbers(date, '-')?.try_into().ok()?;
    let [hour, minute, second] = numbers(clock, ':')?.try_into().ok()?;
    // Days from the civil calendar, whose year is taken to begin in March so that the leap
    // day ends it.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) as f64)
}
