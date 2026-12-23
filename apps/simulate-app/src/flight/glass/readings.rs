//! What the glass flight deck is given to read at one step.

use sim_atmosphere::{AtmosphereError, AtmosphereField, AtmosphereSample};
use sim_core::SimInstant;
use sim_geo::{Geodetic, UtcTime, ecef_to_geodetic};
use sim3x_aircraft::{Installation, Readings, StandbyReadings};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::sensed::{Servos, Traffic};
use sim3x_avionics::suite::afcs::ServoCommands;

use super::{Flight, GLASS_PERIOD, Mode};
use crate::sensor_bus::{SensorErrors, sensed_specific_force};
use crate::weather_rig::SharedWeatherField;
use crate::world_surface::WorldSurfaceHandle;

/// Gas constant of dry air, J/(kg·K).
const AIR_GAS_J_KG_K: f64 = 287.052_87;

/// The simulated weather as ground stations observe it, at the hour it is held at.
struct Observed {
    field: SharedWeatherField,
    utc: UtcTime,
}

impl AtmosphereField for Observed {
    fn sample(&self, at: &Geodetic, _utc: UtcTime) -> Result<AtmosphereSample, AtmosphereError> {
        self.field.sample(at, self.utc)
    }
}

/// Height of the terrain model's ground at `at`, feet above mean sea level.
pub(super) fn ground_ft(surface: &WorldSurfaceHandle, at: LatLon) -> Option<f64> {
    let place = Geodetic::from_degrees(at.lat_deg, at.lon_deg, 0.0);
    Some(surface.orthometric_ground_m(&place)? * FEET_PER_METRE)
}

impl Flight {
    /// Steps the avionics on the sensors as they are now, and passes on what they ask of
    /// the servos.
    pub(super) fn step_glass(&mut self, deck: &mut Installation) {
        let Ok(utc) = self.sim_epoch().utc_at(self.now()) else {
            return;
        };
        let database = self.glass_database();
        let truth = self.vehicle_state();
        let errors = self.sensor_errors(false).unwrap_or_default();
        let air = self.air_data_of(&truth, &errors).map(|air| air.value);
        // The standby instrument has sensors of its own: what the primary ones err by is
        // not in what it measures.
        let own = SensorErrors::default();
        let standby_air = self.air_data_of(&truth, &own).map(|air| air.value);
        let standby = StandbyReadings {
            motion: truth,
            specific_force_m_s2: sensed_specific_force(self.specific_force_frd_m_s2(), &own),
            indicated_m_s: standby_air.map(|air| air.indicated_airspeed_m_s()),
            static_pa: standby_air.and_then(|air| air.static_pressure_pa),
        };
        let weather = Observed {
            field: self.weather.shared(),
            utc: self.weather.effective_utc(utc),
        };
        let readings = Readings {
            utc_s: utc.unix_seconds(),
            solution: Some(self.estimated_vehicle_state()),
            reference: true,
            fix: true,
            specific_force_m_s2: sensed_specific_force(self.specific_force_frd_m_s2(), &errors),
            indicated_m_s: air.map(|air| air.indicated_airspeed_m_s()),
            static_pa: air.and_then(|air| air.static_pressure_pa),
            standby: Some(standby),
            outside_air_k: air.and_then(|air| {
                Some(air.static_pressure_pa? / (air.density_kg_m3 * AIR_GAS_J_KG_K))
            }),
            airframe: &self.articulation(),
            antenna: ecef_to_geodetic(truth.position_ecef),
            traffic: Some(self.glass.traffic_at(self.now())),
            ground_weather: Some(&weather),
            servos: self.servo_report(),
        };
        let asked = deck.step(readings, database.as_ref(), GLASS_PERIOD.as_seconds());
        self.queue_servos(asked);
    }

    /// Has the autopilot's servos do as `asked` from the next step of the aircraft on.
    pub(super) fn queue_servos(&self, asked: ServoCommands) {
        if let Mode::Free { world, .. } = &self.mode
            && let Some(session) = world.session()
        {
            session.block().queue_servos(asked, self.glass.yoke);
        }
    }

    fn servo_report(&self) -> Servos {
        let Mode::Free { world, .. } = &self.mode else {
            return Servos::default();
        };
        world
            .session()
            .and_then(|session| session.block().plant().autopilot_c172())
            .map_or_else(Servos::default, |c172| c172.servo_report(self.glass.yoke))
    }
}

/// What the traffic receiver heard, and when.
#[derive(Debug, Clone, Default)]
pub(super) struct Heard {
    pub(super) at: SimInstant,
    pub(super) traffic: Vec<Traffic>,
}

impl Heard {
    /// The aircraft heard, their ages counted to `now`.
    pub(super) fn aged(&self, now: SimInstant) -> Vec<Traffic> {
        let since_s = if now > self.at {
            now.duration_since(self.at).as_seconds()
        } else {
            0.0
        };
        let mut traffic = self.traffic.clone();
        for other in &mut traffic {
            other.age_s += since_s;
        }
        traffic
    }
}
