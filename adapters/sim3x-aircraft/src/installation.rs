//! The avionics and the units wired to them.

use glam::DVec3;
use sim_atmosphere::AtmosphereField;
use sim_core::{AirframeArticulation, VehicleState};
use sim_geo::{Geodetic, LocalFrame, ecef_to_geodetic, egm96_undulation_m};
use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon, METRES_PER_NM, wrap_360};
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::sensed::units::RadioUnits;
use sim3x_avionics::sensed::{Ages, Attitude, GpsFix, Sensed, Servos, Traffic};
use sim3x_avionics::suite::afcs::ServoCommands;
use sim3x_avionics::suite::engine::EngineCommand;

use crate::air_data::{AirDataComputer, Pressures, in_g, upward};
use crate::data_link::{self, DataLink};
use crate::radio::Receivers;
use crate::{daylight, engine, satellites};

const SECONDS_PER_HOUR: f64 = 3_600.0;
/// Horizontal error the receiver estimates for itself with corrections in use, feet.
const FIX_ACCURACY_FT: f64 = 6.0;
/// Slower than this over the ground a track means nothing, knots.
const LEAST_TRACK_KT: f64 = 1.0;

/// What the aircraft's sensors give at one moment.
#[derive(Clone)]
pub struct Readings<'a> {
    /// Coordinated universal time, seconds since 1970.
    pub utc_s: f64,
    /// The navigation solution of the attitude reference and the satellite receiver.
    pub solution: Option<VehicleState>,
    /// The satellite receiver has a fix.
    pub fix: bool,
    /// Specific force at the accelerometers, body axes, metres per second squared.
    pub specific_force_m_s2: Option<DVec3>,
    /// Indicated airspeed, metres per second.
    pub indicated_m_s: Option<f64>,
    /// Pressure at the static port, pascals.
    pub static_pa: Option<f64>,
    /// Temperature of the outside air, kelvin.
    pub outside_air_k: Option<f64>,
    /// The engine, the tanks, the surfaces and the wheels.
    pub airframe: &'a AirframeArticulation,
    /// Where the radio antennas stand among the stations.
    pub antenna: Geodetic,
    /// The other aircraft the traffic receiver hears; absent when it does not work.
    pub traffic: Option<Vec<Traffic>>,
    /// The weather the ground stations of the data link observe; absent when the receiver
    /// does not work.
    pub ground_weather: Option<&'a dyn AtmosphereField>,
    /// The autopilot's servos.
    pub servos: Servos,
}

/// The flight deck in its aircraft.
#[derive(Debug, Clone, PartialEq)]
pub struct Installation {
    /// The avionics.
    pub suite: Suite,
    air: AirDataComputer,
    receivers: Receivers,
    data_link: DataLink,
    uptime_s: f64,
}

impl Installation {
    /// `suite` as its power comes on, `uptime_s` seconds ago.
    #[must_use]
    pub fn new(suite: Suite, uptime_s: f64) -> Self {
        Self {
            suite,
            air: AirDataComputer::default(),
            receivers: Receivers::default(),
            data_link: DataLink::default(),
            uptime_s,
        }
    }

    /// Steps the avionics by `dt_s` on `readings`, and gives what the servos are to do.
    pub fn step(&mut self, readings: Readings<'_>, db: &dyn NavDb, dt_s: f64) -> ServoCommands {
        self.uptime_s += dt_s;
        let sensed = self.sense(readings, db, dt_s);
        self.fuelled(&sensed, db);
        self.suite.step(sensed, dt_s, db);
        self.suite.afcs.servo_commands()
    }

    /// Tells a fuel computer that was never set what is in the tanks, as whoever filled them
    /// did.
    fn fuelled(&mut self, sensed: &Sensed, db: &dyn NavDb) {
        let engine = &sensed.engine;
        let tanks = engine.fuel_left_gal.zip(engine.fuel_right_gal);
        if let (false, Some((left, right))) = (self.suite.engine.fuel_set, tanks) {
            let filled = EngineCommand::FuelRemaining(left + right);
            self.suite.command(Command::Engine(filled), db).ok();
        }
    }

    fn sense(&mut self, readings: Readings<'_>, db: &dyn NavDb, dt_s: f64) -> Sensed {
        let motion = readings
            .solution
            .map(|state| Motion::of(&state, readings.specific_force_m_s2));
        let on_ground = readings.airframe.gear_wow.iter().any(|on| *on);
        let speeds = self.suite.aircraft.speeds;
        let flaps = (readings.airframe.flap_deg / FULL_FLAPS_DEG).clamp(0.0, 1.0);
        let stall_kt =
            speeds.stall_clean_kt + flaps * (speeds.stall_flaps_kt - speeds.stall_clean_kt);
        let pressures = readings.static_pa.map(|static_pa| Pressures {
            indicated_m_s: readings.indicated_m_s.unwrap_or(0.0),
            static_pa,
            temperature_k: readings.outside_air_k,
            upward_m_s2: motion.and_then(|m| m.upward_m_s2),
            normal_g: motion.and_then(|m| m.force_g).map(|force| -force.z),
        });
        let place = LatLon::new(
            readings.antenna.lat_rad.to_degrees(),
            readings.antenna.lon_rad.to_degrees(),
        );
        let weather = readings
            .ground_weather
            .map(|air| self.data_link.listen(place, readings.utc_s, air, db));
        let (utc_s, air) = (readings.utc_s, readings.ground_weather);
        let heard = readings.traffic;
        let receiver = data_link::receiver(heard.is_some(), readings.fix, air.is_some());
        let traffic = heard.map(|heard| data_link::transponding(heard, utc_s, air));
        let aligning = (self.uptime_s < ALIGN_S).then_some(self.uptime_s / ALIGN_S);
        Sensed {
            uptime_s: self.uptime_s,
            utc_s: readings.fix.then_some(readings.utc_s),
            air: self.air.step(pressures, stall_kt, dt_s),
            attitude: motion
                .filter(|_| aligning.is_none())
                .map(|m| m.attitude(db)),
            aligning,
            standby: None,
            gps: motion.filter(|_| readings.fix).map(|m| m.fix()),
            satellites: satellites::in_view(readings.antenna, readings.utc_s),
            engine: engine::sense(readings.airframe),
            nav: self.receivers.receive(&self.suite, readings.antenna),
            com_receiving: [false; 2],
            com_transmitting: [false; 2],
            data_link: receiver,
            units: RadioUnits::default(),
            traffic,
            weather,
            on_ground,
            marker: None,
            servos: readings.servos,
            light_bus: None,
            cockpit_lux: Some(daylight::on_the_panel_lux(readings.antenna, readings.utc_s)),
            // The host samples every unit for this very step.
            ages: Ages::default(),
        }
    }
}

/// Time from power-up until the attitude reference has aligned itself, seconds.
const ALIGN_S: f64 = 30.0;
/// Flap angle of the landing stall speed, degrees.
const FULL_FLAPS_DEG: f64 = 30.0;

/// The navigation solution in the terms the displays use.
#[derive(Debug, Clone, Copy)]
struct Motion {
    position: Geodetic,
    /// Velocity north, east and down, metres per second.
    velocity: DVec3,
    /// Roll, pitch and true heading, radians.
    angles: DVec3,
    rates: DVec3,
    force_g: Option<DVec3>,
    upward_m_s2: Option<f64>,
}

impl Motion {
    fn of(state: &VehicleState, specific_force_m_s2: Option<DVec3>) -> Self {
        let position = ecef_to_geodetic(state.position_ecef);
        let frame = LocalFrame::at(&position);
        let axis = |body: DVec3| frame.ecef_to_ned_vector(state.attitude * body);
        let (nose, right, down) = (axis(DVec3::X), axis(DVec3::Y), axis(DVec3::Z));
        Self {
            position,
            velocity: frame.ecef_to_ned_vector(state.velocity_ecef),
            angles: DVec3::new(
                right.z.atan2(down.z),
                (-nose.z).clamp(-1.0, 1.0).asin(),
                nose.y.atan2(nose.x),
            ),
            rates: state.angular_rate_body,
            force_g: specific_force_m_s2
                .map(|force| DVec3::new(in_g(force.x), in_g(force.y), in_g(force.z))),
            upward_m_s2: specific_force_m_s2.map(|force| upward(axis(force).z)),
        }
    }

    fn at(&self) -> LatLon {
        LatLon::new(
            self.position.lat_rad.to_degrees(),
            self.position.lon_rad.to_degrees(),
        )
    }

    fn attitude(&self, db: &dyn NavDb) -> Attitude {
        let (roll, pitch) = (self.angles.x, self.angles.y);
        let turn = (self.rates.y * roll.sin() + self.rates.z * roll.cos()) / pitch.cos().max(0.1);
        let force = self.force_g.unwrap_or(DVec3::new(0.0, 0.0, -1.0));
        let heading_true = self.angles.z.to_degrees();
        Attitude {
            pitch_deg: pitch.to_degrees(),
            roll_deg: roll.to_degrees(),
            heading_deg: Some(wrap_360(heading_true - db.variation_deg(self.at()))),
            heading_doubtful: false,
            turn_rate_dps: turn.to_degrees(),
            lateral_g: force.y,
            normal_g: -force.z,
        }
    }

    fn fix(&self) -> GpsFix {
        let geoid_m = egm96_undulation_m(self.position.lat_rad, self.position.lon_rad);
        let ground_speed_kt =
            self.velocity.x.hypot(self.velocity.y) * SECONDS_PER_HOUR / METRES_PER_NM;
        let track = if ground_speed_kt < LEAST_TRACK_KT {
            self.angles.z
        } else {
            self.velocity.y.atan2(self.velocity.x)
        };
        GpsFix {
            at: self.at(),
            altitude_ft: (self.position.height_m - geoid_m) * FEET_PER_METRE,
            ground_speed_kt,
            track_deg: wrap_360(track.to_degrees()),
            vertical_fpm: -self.velocity.z * FEET_PER_METRE * 60.0,
            accuracy_ft: FIX_ACCURACY_FT,
            augmented: true,
        }
    }
}
