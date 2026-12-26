//! What the aircraft itself believes: the onboard sensor bus's navigation solution and
//! sensed instruments, which every controller and display reads in place of truth.
//!
//! The Apollo scenarios do not use the bus: those spacecraft carry their own
//! guidance-computer instruments (attitude to J2000, not ECEF), so they read truth here.

use glam::DVec3;
use mbd_airdata::{cas_from_impact_pressure_m_s, impact_pressure_from_cas_pa};
use sim_apollo::CockpitInstrumentSnapshot;
use sim_avionics_bay::AirData;
use sim_core::{SimInstant, VehicleState};
use sim_geo::BodyEllipsoid;
use sim_indicate::AirDataReading;
use sim_scenario::ScenarioProfile;

use super::Flight;
use crate::chain_avionics;
use crate::sensor_bus::{
    OnboardSensorBus, SensorErrors, SensorRealism, sensed_cockpit, sensed_specific_force,
};
use crate::world_surface::WorldSurfaceHandle;

#[cfg(test)]
mod tests;

/// Every onboard reading of one display frame.
#[derive(Debug, Clone, Copy)]
pub struct OnboardSensorSnapshot {
    /// Navigation solution (GNSS/INS position and velocity, AHRS attitude and rates).
    pub estimated_vehicle: VehicleState,
    /// Pitot-static air data, `None` above the static port's floor or off Earth.
    pub air_data: Option<AirDataReading>,
    /// Cockpit instruments with attitude and rate gyros reading the navigation solution.
    pub cockpit: CockpitInstrumentSnapshot,
    /// Accelerometer specific force, body FRD, m/s², when the plant models it.
    pub specific_force_frd_m_s2: Option<DVec3>,
}

impl Flight {
    /// The world surface this flight's ground contact and spawns read.
    #[must_use]
    pub const fn world_surface(&self) -> &WorldSurfaceHandle {
        &self.surface
    }

    /// Active onboard sensor realism.
    #[must_use]
    pub const fn sensor_realism(&self) -> SensorRealism {
        self.sensors.realism()
    }

    /// Switches to `realism`, restarting the sensor errors from their seed while preserving
    /// the pilot's Kollsman barometric setting.
    pub fn set_sensor_realism(&mut self, realism: SensorRealism) {
        let qnh = self.sensors.altimeter_setting_hpa();
        self.sensors = OnboardSensorBus::new(realism);
        self.sensors.set_altimeter_setting_hpa(qnh);
    }

    /// Updates the onboard sensor bus's Kollsman barometric reference (`hPa`), driving both
    /// `Indicate` PFD/HUD readouts and 3D cockpit panel altimeters.
    pub fn set_altimeter_setting_hpa(&mut self, hpa: f64) {
        self.sensors.set_altimeter_setting_hpa(hpa);
    }

    /// Cycles to the next [`SensorRealism`] and returns it.
    pub fn cycle_sensor_realism(&mut self) -> SensorRealism {
        let next = self.sensors.realism().next();
        self.set_sensor_realism(next);
        next
    }

    /// Sensor errors the vehicle flies with, or `None` where the bus does not apply.
    pub(super) fn sensor_errors(&self, display: bool) -> Option<SensorErrors> {
        self.errors_in_flight(if display {
            self.sensors.errors_at(self.display_phase())
        } else {
            self.sensors.current()
        })
    }

    /// The errors the vehicle flies with when those of the sensors themselves are `quiet`,
    /// or `None` where the bus does not apply.
    pub(super) fn errors_in_flight(&self, quiet: SensorErrors) -> Option<SensorErrors> {
        let apollo = matches!(
            self.profile(),
            Some(ScenarioProfile::Apollo11LunarLanding | ScenarioProfile::Apollo11CapsuleReentry)
        );
        if apollo || self.world().body() != BodyEllipsoid::WGS84 {
            return None;
        }
        let position = self.radio.position.as_ref();
        Some(position.map_or(quiet, |fix| fix.errors(quiet, self.now())))
    }

    /// Navigation solution at the latest physics step, never raw truth unless
    /// [`SensorRealism::Ideal`].
    #[must_use]
    pub fn estimated_vehicle_state(&self) -> VehicleState {
        if let Some((_, held)) = self.chain_avionics() {
            return held;
        }
        let truth = self.vehicle_state();
        let body = self.world().body();
        self.sensor_errors(false)
            .map_or(truth, |errors| errors.estimate(body, &truth))
    }

    /// Navigation solution as displays draw it: [`Self::display_vehicle_state`] with the
    /// sensor errors interpolated by the same sub-step phase, so it is as smooth as the
    /// window yet keeps the estimator's offset from truth.
    #[must_use]
    pub fn display_estimated_vehicle_state(&self) -> VehicleState {
        if let Some((_, held)) = self.chain_avionics() {
            return held;
        }
        let truth = self.display_vehicle_state();
        let body = self.world().body();
        self.sensor_errors(true)
            .map_or(truth, |errors| errors.estimate(body, &truth))
    }

    /// The instant the onboard displays draw. On the real chain every reading they take
    /// is the flight controller's account, stamped at its cycle, so the displays draw at
    /// that cycle: a host whose own clock runs ahead of or behind the controller's (a
    /// page that paces the flight) would otherwise skew one frame's readings apart.
    #[must_use]
    pub fn display_instant(&self) -> SimInstant {
        self.chain_avionics()
            .map_or_else(|| self.now(), |(avionics, _)| avionics.at)
    }

    /// Pitot-static air data of the aircraft at `truth`, sensed with `errors` and with the
    /// position error of its own pitot-static system.
    pub(super) fn air_data_of(
        &self,
        truth: &VehicleState,
        errors: &SensorErrors,
    ) -> Option<AirDataReading> {
        let now = self.now();
        let utc = self.sim_epoch().utc_at(now).ok()?;
        let mut reading = self.sensors.air_data_in(
            now,
            self.weather.effective_utc(utc),
            truth,
            errors,
            &self.weather.shared(),
        )?;
        if let Some(pec) = self.pitot_static_calibration() {
            let ias_m_s = pec.cas_to_ias_at_flap_deg_m_s(
                self.articulation().flap_deg,
                reading.value.calibrated_airspeed_m_s(),
            );
            reading.value = reading.value.with_pec_indicated_airspeed_m_s(ias_m_s);
        }
        Some(reading)
    }

    /// What the ports and the temperature probe of the aircraft at `truth` measure for
    /// installed avionics, with `errors` and with the error of where its ports are.
    pub(super) fn ports_of(&self, truth: &VehicleState, errors: &SensorErrors) -> Option<AirData> {
        let utc = self
            .weather
            .effective_utc(self.sim_epoch().utc_at(self.now()).ok()?);
        let mut ports = self
            .sensors
            .ports_in(utc, truth, errors, &self.weather.shared())?;
        if let (Some(pec), Some(impact_pa)) = (self.pitot_static_calibration(), ports.impact_pa) {
            let ias_m_s = pec.cas_to_ias_at_flap_deg_m_s(
                self.articulation().flap_deg,
                cas_from_impact_pressure_m_s(impact_pa),
            );
            ports.impact_pa = Some(impact_pressure_from_cas_pa(ias_m_s));
        }
        Some(ports)
    }

    /// Every onboard reading for the current display frame.
    #[must_use]
    pub fn onboard_sensors(&self) -> OnboardSensorSnapshot {
        let cockpit = self.cockpit();
        // On the real chain the flight controller's own account is the onboard reading.
        if let Some((avionics, held)) = self.chain_avionics() {
            return OnboardSensorSnapshot {
                estimated_vehicle: held,
                air_data: chain_avionics::air_data_reading(&avionics),
                cockpit: at_instant(sensed_cockpit(cockpit, &held), avionics.at),
                specific_force_frd_m_s2: avionics.specific_force_body_m_s2,
            };
        }
        let truth = self.display_vehicle_state();
        let force = self.specific_force_frd_m_s2();
        let Some(errors) = self.sensor_errors(true) else {
            return OnboardSensorSnapshot {
                estimated_vehicle: truth,
                air_data: None,
                cockpit,
                specific_force_frd_m_s2: force,
            };
        };
        let estimated_vehicle = self.display_estimated_vehicle_state();
        let air_data = self.air_data_of(&truth, &errors);
        OnboardSensorSnapshot {
            estimated_vehicle,
            air_data,
            cockpit: sensed_cockpit(cockpit, &estimated_vehicle),
            specific_force_frd_m_s2: sensed_specific_force(force, &errors),
        }
    }
}

/// `cockpit` with every reading the displays take stamped at `at`: the instant of the
/// flight controller's account the readings were taken from.
fn at_instant(mut cockpit: CockpitInstrumentSnapshot, at: SimInstant) -> CockpitInstrumentSnapshot {
    cockpit.timestamp = at;
    cockpit.attitude.timestamp = at;
    cockpit.pgns_attitude.timestamp = at;
    cockpit.ags_attitude.timestamp = at;
    cockpit.body_rate_rad_s.timestamp = at;
    cockpit
}
