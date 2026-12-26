//! What installed avionics are given to read at one step.

use glam::DQuat;
use sim_atmosphere::{AtmosphereError, AtmosphereField, AtmosphereSample};
use sim_avionics_bay::{
    AirData, Asks, Attitude, HeardTraffic, Readings, SatelliteFix, SatelliteReceiver, ServoReport,
    StandbyReadings, Units,
};
use sim_core::{SimInstant, SourceValidity, StampedReading, TickSpan, VehicleState};
use sim_geo::{Geodetic, LocalFrame, UtcTime, ecef_to_geodetic, geodetic_to_ecef};
use sim_rf::{RadarSurface, RfScene, SceneryTerrain, SurfacePatch};
use sim_scenery::SceneryError;
use tracing::warn;

use super::{Desk, Fitted, Flight, Mode};
use crate::flight::position_fix::PositionFix;
use crate::sensor_bus::{SensorErrors, UnitErrors, sensed_specific_force};
use crate::weather_rig::SharedWeatherField;
use crate::world_surface::WorldSurfaceHandle;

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

/// The ground that hides a transmitter from the antennas.
///
/// It reads the elevation surface anew for every sample. The avionics may look a height up
/// themselves while they listen, and a thread that holds the surface already can wait
/// forever when it asks for it again.
struct Terrain<'a>(&'a WorldSurfaceHandle);

impl RadarSurface for Terrain<'_> {
    fn patch(&self, at: &Geodetic) -> Result<Option<SurfacePatch>, SceneryError> {
        SceneryTerrain(&*self.0.read()).patch(at)
    }
}

/// What the units of each kind measure at one moment, the first unit first.
struct Measured<'a> {
    receivers: Vec<SatelliteReceiver<'a>>,
    attitudes: Vec<Option<StampedReading<Attitude>>>,
    air: Vec<Option<StampedReading<AirData>>>,
    standby: Vec<Option<StampedReading<StandbyReadings>>>,
}

impl Flight {
    /// Steps the avionics `fitted`, which step every `period`, on the sensors as they are
    /// now, and passes on what they ask of the aircraft.
    pub(super) fn step_avionics(&mut self, fitted: &mut Fitted, period: TickSpan) {
        let utc = match self.sim_epoch().utc_at(self.now()) {
            Ok(utc) => utc,
            Err(err) => {
                warn!(%err, "the avionics missed a step: the flight has no UTC now");
                return;
            }
        };
        let realism = self.sensors.realism();
        for unit in &mut fitted.further {
            unit.step(realism, period.as_seconds());
        }
        let truth = self.vehicle_state();
        let weather = Observed {
            field: self.weather.shared(),
            utc: self.weather.effective_utc(utc),
        };
        let air = weather.field.world();
        let terrain = Terrain(self.world_surface());
        if let Some(desk) = fitted.desk.as_mut() {
            desk.carry_out_due(self.now());
        }
        let controls = fitted.desk.iter().flat_map(Desk::told);
        let signals: Vec<Option<f64>> = self.told().iter().copied().chain(controls).collect();
        let traffic = self.bay.heard.aged(self.now());
        let measured = self.measured(&truth, &fitted.avionics.units(), &fitted.further);
        let asked = fitted.avionics.step(&Readings {
            now: self.master_now(),
            receivers: &measured.receivers,
            attitudes: &measured.attitudes,
            air: &measured.air,
            standby: &measured.standby,
            airframe: &self.articulation(),
            airframe_at: self.now(),
            antenna: self.listener(&truth, self.bay.runway),
            around: RfScene {
                air: air.as_ref(),
                surface: &terrain,
                emitters: self.transmitters.on_air(self.now()),
                utc: weather.utc,
            },
            traffic: &traffic,
            weather: &weather,
            servos: self.servo_report().unwrap_or_default(),
            signals: &signals,
            signals_at: self.told_at(),
        });
        let asks = fitted.avionics.asks().map_or(&[][..], Asks::values);
        self.pass_on(asked, asks, period);
        use super::Handover;
        fitted.handover = match fitted.handover {
            Handover::Starting => Handover::Ready,
            Handover::Requested => Handover::Answer(fitted.avionics.take_autopilot()),
            other => other,
        };
    }

    /// What `units` measure of the aircraft at `truth`, the first of each kind with the
    /// errors of the aircraft's own sensors and the `further` ones with theirs.
    fn measured(
        &self,
        truth: &VehicleState,
        units: &Units,
        further: &[UnitErrors],
    ) -> Measured<'_> {
        let at = self.now();
        let quiet = further.iter().map(UnitErrors::current);
        let errors: Vec<SensorErrors> = std::iter::once(self.sensors.current())
            .chain(quiet)
            .map(|quiet| self.errors_in_flight(quiet).unwrap_or_default())
            .collect();
        let of = |count: u8| errors.iter().take(usize::from(count));
        let force = self.specific_force_frd_m_s2();
        let attitudes = of(units.attitudes).map(|errors| {
            let attitude = Attitude {
                body_to_level: sensed_attitude(truth, errors),
                rates_body_rad_s: truth.angular_rate_body + errors.rate_body_rad_s,
                specific_force_m_s2: sensed_specific_force(force, errors),
            };
            Some(measured_at(at, attitude))
        });
        let air = |errors| self.ports_of(truth, errors);
        // A standby instrument has sensors of its own: what the primary ones err by is not
        // in what it measures.
        let own = SensorErrors::default();
        let standby = StandbyReadings {
            motion: *truth,
            specific_force_m_s2: sensed_specific_force(force, &own),
            air: air(&own),
        };
        let position = self.radio.position.as_ref();
        let receivers = position.into_iter().flat_map(|set| {
            of(units.receivers).map(|errors| SatelliteReceiver {
                fix: self.satellite_fix(set, errors),
                satellites: set.in_view(),
            })
        });
        Measured {
            receivers: receivers.collect(),
            attitudes: attitudes.collect(),
            air: of(units.air)
                .map(|errors| Some(measured_at(at, air(errors)?)))
                .collect(),
            standby: vec![Some(measured_at(at, standby)); usize::from(units.standby)],
        }
    }

    /// The last fix of `set`, with the `errors` that it flies with.
    fn satellite_fix(&self, set: &PositionFix, errors: &SensorErrors) -> Option<SatelliteFix> {
        let (fix, solution) = set.fix()?;
        let there = ecef_to_geodetic(fix.state.position_ecef);
        let frame = LocalFrame::at(&there);
        let off = frame.ned_to_ecef() * errors.position_ned_m;
        let velocity = frame.ecef_to_ned_vector(fix.state.velocity_ecef);
        Some(SatelliteFix {
            at: fix.at,
            utc: self.sim_epoch().utc_at(fix.at).ok()?,
            position: ecef_to_geodetic(geodetic_to_ecef(&there) + off),
            velocity_ned_m_s: velocity + errors.velocity_ned_m_s,
            accuracy: solution.accuracy,
            protection: solution.protection,
            corrected: solution.corrected,
            height_held: solution.height_held,
        })
    }

    /// What the aircraft's servos tell; nothing in one that has none for avionics. In an
    /// aircraft with systems the servos are theirs.
    pub(in crate::flight) fn servo_report(&self) -> Option<ServoReport> {
        if let Some(fitted) = self.fitted() {
            return fitted.servo_report();
        }
        let Mode::Free { world, .. } = &self.mode else {
            return None;
        };
        let c172 = world.session()?.block().plant().autopilot_c172()?;
        Some(c172.servo_report())
    }
}

/// How the attitude reference finds the aircraft at `truth` lie.
fn sensed_attitude(truth: &VehicleState, errors: &SensorErrors) -> DQuat {
    let here = ecef_to_geodetic(truth.position_ecef);
    let level = DQuat::from_mat3(&LocalFrame::at(&here).ned_to_ecef());
    let sensed = truth.attitude * DQuat::from_scaled_axis(errors.attitude_body_rad);
    let east_rad = sim_indicate::magnetic_variation_rad(here).unwrap_or(0.0);
    (DQuat::from_rotation_z(-east_rad) * level.conjugate() * sensed).normalize()
}

/// A `value` that a sensor inside its accuracy measured `at` this instant.
const fn measured_at<T>(at: SimInstant, value: T) -> StampedReading<T> {
    StampedReading::new(value, at, SourceValidity::Valid)
}

/// What the traffic receiver heard, and when.
#[derive(Debug, Clone, Default)]
pub(super) struct Heard {
    pub(super) at: SimInstant,
    pub(super) traffic: Vec<HeardTraffic>,
}

impl Heard {
    /// The aircraft heard, their ages counted to `now`.
    fn aged(&self, now: SimInstant) -> Vec<HeardTraffic> {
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
