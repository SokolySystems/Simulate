//! The flight deck flying the JSBSim Cessna 172 through its own sensors, its flight
//! controller and its servos. The bounds say that the modes are flown, as a passenger
//! would see it; they are not the tuning's.

use sim_atmosphere::GeoidStandardAtmosphere;
use sim_core::ControlInputs;
use sim_devices::{AirDataSample, indicated_airspeed_m_s};
use sim_flight_chain::{
    C172_RATE_HZ, C172Board, C172Setup, SharedAir, VehicleId, c172_board, c172_sensor_suite,
};
use sim_geo::{Geodetic, UtcTime, ecef_to_geodetic, egm96_undulation_m};
use sim3x_avionics::Suite;
use sim3x_avionics::aircraft::c172s;
use sim3x_avionics::command::{Command, Select};
use sim3x_avionics::demo::{FIELD, World};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon, wrap_180};
use sim3x_avionics::sensed::Yoke;
use sim3x_avionics::suite::afcs::{AfcsKey, ServoCommands};

use crate::{AttitudeServos, Installation, Readings, StandbyReadings};

mod data_link;
mod modes;
mod protection;
mod receiver;
mod sensing;
mod standby;

/// Cycles of the flight controller between two steps of the avionics.
const CYCLES: u64 = 5;
const STEP_S: f64 = CYCLES as f64 / C172_RATE_HZ as f64;
const START_UNIX_S: f64 = 1_783_000_000.0;
const START_FT: f64 = 3_000.0;
const CRUISE_M_S: f64 = 55.0;
/// Seconds the power has been on when a flight begins: long enough to have aligned.
const WARM_S: f64 = 60.0;

/// Units that have failed.
#[derive(Debug, Clone, Copy, Default)]
struct Broken {
    reference: bool,
    satellites: bool,
    static_port: bool,
    /// What the pitot tube loses of the airspeed, metres per second.
    pitot_m_s: f64,
}

/// The aeroplane, its flight deck and its pilot.
struct Flown {
    board: C172Board,
    deck: Installation,
    servos: AttitudeServos,
    yoke: Yoke,
    world: World,
    /// What the pilot holds on the controls.
    hands: ControlInputs,
    asked: ServoCommands,
    air: Option<AirDataSample>,
    broken: Broken,
    elapsed_s: f64,
}

impl Flown {
    /// In trimmed flight at `at` on the true heading `heading_deg`, the avionics up and the
    /// flight controller ready.
    fn at(at: LatLon, heading_deg: f64) -> Self {
        let geoid_m = egm96_undulation_m(at.lat_deg.to_radians(), at.lon_deg.to_radians());
        let position =
            Geodetic::from_degrees(at.lat_deg, at.lon_deg, START_FT / FEET_PER_METRE + geoid_m);
        let setup = C172Setup {
            vehicle: VehicleId::new(1),
            origin: Geodetic {
                height_m: geoid_m,
                ..position
            },
            position,
            heading_rad: heading_deg.to_radians(),
            speed_m_s: CRUISE_M_S,
            utc: UtcTime::from_unix_seconds(START_UNIX_S),
            decimal_year: 2026.5,
            seed: 11,
        };
        let suite = c172_sensor_suite(2026.5, 11);
        let air = SharedAir::new(GeoidStandardAtmosphere::new());
        let board = c172_board(&setup, &suite, air).unwrap();
        let hands = board.airframe().trim();
        let mut flown = Self {
            board,
            deck: Installation::new(Suite::new(c172s("N12345")), WARM_S),
            servos: AttitudeServos::default(),
            yoke: Yoke::default(),
            world: World::default(),
            hands,
            asked: ServoCommands::default(),
            air: None,
            broken: Broken::default(),
            elapsed_s: 0.0,
        };
        flown.fly(10.0);
        flown
    }

    fn send(&mut self, command: Command) {
        self.deck.suite.command(command, &self.world).unwrap();
    }

    fn press(&mut self, key: AfcsKey) {
        self.send(Command::Afcs(key));
    }

    /// One step of the avionics and the cycles of the flight controller before it.
    fn step(&mut self) {
        self.board.airframe_mut().set_pilot_controls(self.hands);
        self.servos
            .drive(&mut self.board, &self.asked, self.yoke, STEP_S);
        for _ in 0..CYCLES {
            self.board.step().unwrap();
            self.air = self.board.last_samples().air_data.or(self.air);
        }
        self.elapsed_s += STEP_S;
        let avionics = self.board.avionics();
        let airframe = self.board.airframe().fdm().articulation();
        let broken = self.broken;
        let indicated_m_s = self
            .air
            .and_then(|air| air.differential_pressure_pa)
            .map(indicated_airspeed_m_s);
        let static_pa = self.air.map(|air| air.static_pressure_pa);
        let readings = Readings {
            utc_s: START_UNIX_S + self.elapsed_s,
            solution: avionics.estimate,
            reference: !broken.reference,
            fix: !broken.satellites,
            specific_force_m_s2: avionics.specific_force_body_m_s2,
            indicated_m_s: indicated_m_s.map(|m_s| m_s - broken.pitot_m_s),
            static_pa: static_pa.filter(|_| !broken.static_port),
            standby: Some(StandbyReadings {
                motion: self.board.true_state(),
                specific_force_m_s2: avionics.specific_force_body_m_s2,
                indicated_m_s,
                static_pa,
            }),
            outside_air_k: self.air.map(|air| air.static_temperature_k),
            airframe: &airframe,
            antenna: self.position(),
            traffic: Some(Vec::new()),
            ground_weather: None,
            servos: self.servos.report(&self.board, self.yoke),
        };
        self.asked = self.deck.step(readings, &self.world, STEP_S);
    }

    fn fly(&mut self, seconds: f64) {
        self.watch(seconds, |_| {});
    }

    fn watch(&mut self, seconds: f64, mut each: impl FnMut(&Self)) {
        for _ in 0..(seconds / STEP_S).round() as usize {
            self.step();
            each(self);
        }
    }

    fn position(&self) -> Geodetic {
        ecef_to_geodetic(self.board.true_state().position_ecef)
    }

    /// Where the aeroplane truly is.
    fn place(&self) -> LatLon {
        let position = self.position();
        LatLon::new(position.lat_rad.to_degrees(), position.lon_rad.to_degrees())
    }

    /// Its true height above mean sea level, feet.
    fn height_ft(&self) -> f64 {
        let position = self.position();
        let geoid_m = egm96_undulation_m(position.lat_rad, position.lon_rad);
        (position.height_m - geoid_m) * FEET_PER_METRE
    }

    /// Its bank and pitch as the displays show them, degrees.
    fn bank_pitch(&self) -> [f64; 2] {
        let attitude = self.deck.suite.sensed.attitude.unwrap();
        [attitude.roll_deg, attitude.pitch_deg]
    }

    fn heading_deg(&self) -> f64 {
        self.deck
            .suite
            .sensed
            .attitude
            .unwrap()
            .heading_deg
            .unwrap()
    }

    /// The pilot sets the throttle for `kt` indicated, looking at the airspeed tape.
    fn throttle_for(&mut self, kt: f64) {
        const LEVEL: f64 = 0.62;
        const PER_KT: f64 = 0.03;
        let shown = self.deck.suite.sensed.air.unwrap().ias_kt;
        self.hands.throttle = (LEVEL + PER_KT * (kt - shown)).clamp(0.0, 1.0);
    }

    /// Engages the autopilot in level flight, holding the altitude it is at.
    fn engage_level(&mut self) {
        self.send(Command::Select(Select::HeadingToCurrent));
        self.press(AfcsKey::Autopilot);
        self.press(AfcsKey::Heading);
        self.press(AfcsKey::Altitude);
        self.step();
        assert!(self.deck.suite.afcs.engaged, "the autopilot engaged");
    }
}
