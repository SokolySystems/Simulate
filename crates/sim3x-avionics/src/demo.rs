//! A light aircraft, an airport and a sky to fly the avionics in: what a display shows
//! when no simulator is connected, and what its tests fly.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::vec::Vec;
use libm::{atan, atan2, cos, hypot, pow, round, sin, tan};

mod surroundings;
mod world;

use crate::Suite;
use crate::aircraft::c172s;
use crate::command::{Command, Select};
use crate::earth::{FEET_PER_NM, LatLon, wrap_360};
use crate::navdata::{NavDb, PointKind};
use crate::refusal::Refusal;
use crate::sensed::{
    Ages, AirData, Attitude, DataLink, EngineSensors, GpsFix, NavGuidance, NavSignal,
    ReceiverState, Sensed, Servos, Weather,
};
use crate::suite::engine::EngineLog;
use crate::suite::fms::{PlanCommand, PlanEdit};

pub use world::{World, point};

/// Seconds between two steps of the avionics.
pub const STEP_S: f64 = 0.05;
/// Variation everywhere, degrees.
pub const VARIATION_DEG: f64 = -11.0;
/// Where the test airport is.
pub const FIELD: LatLon = LatLon::new(39.0, -75.5);
/// Its elevation, feet.
pub const FIELD_FT: f64 = 50.0;
/// Its localizer, kilohertz.
pub const LOCALIZER_KHZ: u32 = 110_300;
/// A station a hundred miles of sky around, kilohertz.
pub const VOR_KHZ: u32 = 114_100;

/// What the engine monitor of an aircraft that has flown before has kept.
const FLOWN: EngineLog = EngineLog {
    fuel_remaining_gal: Some(39.6),
    fuel_used_gal: 4.9,
    flow_factor: 1.0,
    tach_h: 1_212.4,
    total_h: 1_460.8,
};
/// Light on the bezel by day, lux.
const DAYLIGHT_LUX: f32 = 5_000.0;

/// The avionics in a light aircraft that does what the director asks.
#[derive(Debug)]
pub struct Flier {
    /// The avionics.
    pub suite: Suite,
    /// What the database knows and the ground is like.
    pub world: World,
    /// Where the aircraft is.
    pub at: LatLon,
    /// Its height above mean sea level, feet.
    pub altitude_ft: f64,
    /// True heading, degrees.
    pub heading_true: f64,
    /// Bank, degrees right wing down.
    pub roll_deg: f64,
    /// Pitch, degrees nose up.
    pub pitch_deg: f64,
    /// True airspeed, knots.
    pub tas_kt: f64,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// Acceleration of full power in level flight, knots per second.
    pub thrust: f64,
    /// Wind toward the north and the east, knots.
    pub wind: [f64; 2],
    /// The satellite receiver works.
    pub gps: bool,
    /// The autopilot's servos.
    pub servos: Servos,
    /// Seconds since power came on.
    pub uptime_s: f64,
    /// The bank and pitch the pilot flies without the autopilot.
    pub hands: Option<[f64; 2]>,
    /// Changes what the sensors give, as a failed one does.
    pub fault: fn(&mut Sensed),
    /// The weather that is broadcast, absent where there is no other aircraft, satellite or
    /// running engine to see either.
    pub weather: Option<Weather>,
}

impl Flier {
    /// Level at 3000 feet and 100 knots, `nm` from the airport on the true bearing
    /// `course_deg`, heading `heading_true`.
    #[must_use]
    pub fn at(course_deg: f64, nm: f64, heading_true: f64) -> Self {
        let mut flier = Self {
            suite: Suite::new(c172s("N12345")),
            world: World::default(),
            at: FIELD.moved(course_deg, nm),
            altitude_ft: 3_000.0,
            heading_true,
            roll_deg: 0.0,
            pitch_deg: 2.0,
            tas_kt: 105.0,
            vs_fpm: 0.0,
            thrust: 0.0,
            wind: [0.0; 2],
            gps: true,
            servos: Servos {
                available: true,
                ..Servos::default()
            },
            uptime_s: 100.0,
            hands: None,
            fault: |_| {},
            weather: None,
        };
        flier.trim_for(105.0);
        flier.fly(1.0);
        flier
    }

    /// On the way to the airport over a country with towns, hills, weather and other
    /// aircraft, for showing the display with nothing connected to it.
    #[must_use]
    pub fn touring() -> Self {
        let mut flier = Self::at(262.0, 24.0, 70.0);
        flier.world = World::country();
        flier.weather = Some(surroundings::weather());
        flier.wind = [-6.0, 11.0];
        flier.uptime_s = 1_900.0;
        flier.suite.engine.restore(&FLOWN);
        for (index, ident) in ["VPBRG", "KTST"].into_iter().enumerate() {
            if let Some(point) = flier.world.named(ident, FIELD).into_iter().next() {
                let insert = PlanCommand::Edit(PlanEdit::Insert(index, Box::new(point)));
                flier.send(Command::Plan(insert));
            }
        }
        flier.send(Command::Plan(PlanCommand::ActivateLeg(0)));
        flier.send(Command::Select(Select::Altitude(3_000.0)));
        flier.send(Command::Select(Select::HeadingToCurrent));
        flier.fly(1.0);
        flier
    }

    /// Sets the power that holds `tas_kt` in level flight.
    pub fn trim_for(&mut self, tas_kt: f64) {
        self.thrust = drag(tas_kt);
    }

    /// Does what the pilot asks of the avionics, which tell the pilot when they cannot.
    pub fn send(&mut self, command: Command) {
        self.ask(command).ok();
    }

    /// Does what the pilot asks of the avionics.
    ///
    /// # Errors
    ///
    /// Returns why the avionics refused.
    pub fn ask(&mut self, command: Command) -> Result<(), Refusal> {
        self.suite.command(command, &self.world)
    }

    fn sensed(&self) -> Sensed {
        let (velocity_n, velocity_e) = self.velocity();
        let track = wrap_360(atan2(velocity_e, velocity_n).to_degrees());
        // Close enough below ten thousand feet: two percent a thousand feet.
        let ias = self.tas_kt / (1.0 + 0.017 * self.altitude_ft / 1_000.0);
        let sensed = Sensed {
            uptime_s: self.uptime_s,
            utc_s: Some(1.8e9 + self.uptime_s),
            air: Some(AirData {
                ias_kt: ias,
                pressure_alt_ft: self.altitude_ft,
                vs_fpm: self.vs_fpm,
                oat_c: Some(15.0 - 0.002 * self.altitude_ft),
                aoa: Some(self.lift_used(ias)),
            }),
            attitude: Some(Attitude {
                pitch_deg: self.pitch_deg,
                roll_deg: self.roll_deg,
                heading_deg: Some(wrap_360(self.heading_true - VARIATION_DEG)),
                heading_doubtful: false,
                turn_rate_dps: self.turn_rate(),
                lateral_g: 0.0,
                normal_g: 1.0 / cos(self.roll_deg.to_radians()),
            }),
            gps: self.gps.then_some(GpsFix {
                at: self.at,
                altitude_ft: self.altitude_ft,
                ground_speed_kt: hypot(velocity_n, velocity_e),
                track_deg: track,
                vertical_fpm: self.vs_fpm,
                accuracy_ft: 10.0,
                augmented: true,
            }),
            engine: EngineSensors::default(),
            nav: [self.receive(0), self.receive(1)],
            data_link: DataLink {
                state: ReceiverState::Operating,
                ..DataLink::default()
            },
            traffic: Some(Vec::new()),
            servos: self.servos,
            cockpit_lux: Some(DAYLIGHT_LUX),
            ages: Ages::default(),
            ..Sensed::default()
        };
        let mut sensed = match &self.weather {
            Some(weather) => surroundings::add(sensed, weather, self.uptime_s),
            None => sensed,
        };
        (self.fault)(&mut sensed);
        sensed
    }

    /// How much of the lift the wing can give at `ias_kt` it is giving, one at the stall.
    fn lift_used(&self, ias_kt: f64) -> f64 {
        const STALL_KT: f64 = 48.0;
        let load = 1.0 / cos(self.roll_deg.to_radians());
        load * pow(STALL_KT / ias_kt.max(25.0), 2.0)
    }

    fn receive(&self, receiver: usize) -> Option<NavSignal> {
        let khz = self.suite.radios.nav.get(receiver)?.active_khz;
        let guidance = match khz {
            LOCALIZER_KHZ => {
                // The antenna stands beyond the far end of the runway.
                let antenna = FIELD.moved(90.0, 0.7);
                let threshold = FIELD.moved(270.0, 0.5);
                let place = self.at.about(antenna, 270.0);
                let right = atan2(place.across_nm, place.along_nm).to_degrees();
                let out = self.at.distance_nm(threshold).max(0.05);
                let up = atan((self.altitude_ft - FIELD_FT - 50.0) / (out * FEET_PER_NM));
                NavGuidance::Localizer {
                    course_deg: wrap_360(90.0 - VARIATION_DEG),
                    right_deg: right,
                    up_deg: Some(3.0 - up.to_degrees()),
                }
            }
            VOR_KHZ => {
                let station = point("TSV", PointKind::Vor, 180.0, 10.0).at;
                NavGuidance::Vor {
                    radial_deg: wrap_360(station.course_deg(self.at) - VARIATION_DEG),
                }
            }
            _ => return None,
        };
        Some(NavSignal {
            khz,
            ident: "TST".to_owned(),
            guidance,
            dme_nm: None,
        })
    }

    fn velocity(&self) -> (f64, f64) {
        let heading = self.heading_true.to_radians();
        let [north, east] = self.wind;
        (
            self.tas_kt * cos(heading) + north,
            self.tas_kt * sin(heading) + east,
        )
    }

    /// Flies for `seconds`.
    pub fn fly(&mut self, seconds: f64) {
        let steps = round(seconds / STEP_S) as u32;
        for _ in 0..steps {
            self.step();
        }
    }

    /// Flies until `done`, for at most `seconds`. True when it was done.
    pub fn fly_until(&mut self, seconds: f64, done: impl Fn(&Self) -> bool) -> bool {
        let steps = round(seconds / STEP_S) as u32;
        for _ in 0..steps {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    fn step(&mut self) {
        self.uptime_s += STEP_S;
        let sensed = self.sensed();
        self.suite.step(sensed, STEP_S, &self.world);
        let asked = self.suite.afcs.servo_commands().follow;
        let [roll, pitch] = match (asked, self.hands) {
            (Some(asked), _) => [asked.roll_deg, asked.pitch_deg],
            (None, Some(hands)) => hands,
            (None, None) => [self.roll_deg, self.pitch_deg],
        };
        self.roll_deg += (roll - self.roll_deg) * STEP_S / 0.7;
        self.pitch_deg += (pitch - self.pitch_deg) * STEP_S / 0.7;
        // The slower it flies, the more of the pitch is angle of attack.
        let incidence = 3.0 * pow(105.0 / self.tas_kt, 2.0) - 1.0;
        let climb = (self.pitch_deg - incidence).to_radians();
        let wanted = self.tas_kt * sin(climb) * FEET_PER_NM / 60.0;
        self.vs_fpm += (wanted - self.vs_fpm) * STEP_S / 0.8;
        self.altitude_ft += self.vs_fpm / 60.0 * STEP_S;
        let accel = self.thrust - drag(self.tas_kt) - 19.05 * sin(climb);
        self.tas_kt += accel * STEP_S;
        self.heading_true = wrap_360(self.heading_true + self.turn_rate() * STEP_S);
        let (north, east) = self.velocity();
        let track = atan2(east, north).to_degrees();
        let nm = hypot(north, east) * STEP_S / 3_600.0;
        self.at = self.at.moved(track, nm);
    }

    /// Rate of a coordinated turn at the present bank, degrees per second.
    fn turn_rate(&self) -> f64 {
        1_091.0 * tan(self.roll_deg.to_radians()) / self.tas_kt
    }

    /// The magnetic heading.
    #[must_use]
    pub fn heading(&self) -> f64 {
        wrap_360(self.heading_true - VARIATION_DEG)
    }
}

/// Deceleration of the drag at `tas_kt`, knots per second.
fn drag(tas_kt: f64) -> f64 {
    let ratio = tas_kt / 105.0;
    1.1 * ratio * ratio + 0.6 / (ratio * ratio)
}
