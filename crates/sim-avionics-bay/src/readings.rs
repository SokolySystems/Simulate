//! What a set of avionics reads at one step.

use glam::{DQuat, DVec3};
use sim_atmosphere::AtmosphereField;
use sim_core::{AirframeArticulation, SimInstant, StampedReading, VehicleState};
use sim_navaids::Listener;
use sim_rf::RfScene;

use crate::{HeardTraffic, SatelliteReceiver, ServoReport};

/// What the aircraft's sensors and receivers have at one moment. Nothing in it is the
/// simulation's truth but the motion of the standby instrument, whose own errors are the
/// maker's to add, and the world around the antennas, of which a set tells its crew no more
/// than its receivers make of it.
///
/// Every sensor says when it measured. The flight model and the avionics step at periods of
/// their own, so the time between two readings is not the time between two steps of the set:
/// a rate is worked out from the instants of the readings. None of them is later than
/// [`now`](Self::now).
///
/// There is one entry for each unit that [`InstalledAvionics::units`] asks for, the first
/// unit first. An entry is `None` while its unit gives nothing. What is there can be used:
/// it is [`Valid`](sim_core::SourceValidity::Valid), or
/// [`Degraded`](sim_core::SourceValidity::Degraded) when the unit is outside its own
/// accuracy. How old it may be is for the reader to say.
///
/// [`InstalledAvionics::units`]: crate::InstalledAvionics::units
#[derive(Clone, Copy)]
pub struct Readings<'a> {
    /// The instant the set steps at, on the flight's clock.
    pub now: SimInstant,
    /// The satellite receivers. Empty in an aircraft without one.
    pub receivers: &'a [SatelliteReceiver<'a>],
    /// The attitude and heading references.
    pub attitudes: &'a [Option<StampedReading<Attitude>>],
    /// The pitot-static systems of the primary instruments.
    pub air: &'a [Option<StampedReading<AirData>>],
    /// What there is for standby instruments to measure.
    pub standby: &'a [Option<StampedReading<StandbyReadings>>],
    /// The engine, the tanks, the surfaces and the wheels.
    pub airframe: &'a AirframeArticulation,
    /// The instant [`airframe`](Self::airframe) is of. The [`servos`](Self::servos) are of
    /// it too, but for those of an aircraft with systems, which are of
    /// [`signals_at`](Self::signals_at).
    pub airframe_at: SimInstant,
    /// Where the aircraft's radio antennas are and how they lie, and the runway in use.
    pub antenna: Listener,
    /// The world the antennas are in, for receivers such as [`sim_navaids::NavReceiver`].
    pub around: RfScene<'a>,
    /// The other aircraft its traffic receiver hears.
    pub traffic: &'a [HeardTraffic],
    /// The weather over the whole region, as stations on the ground observe it. It holds
    /// the hour of the flight's weather, whatever hour it is asked for.
    pub weather: &'a dyn AtmosphereField,
    /// The autopilot's servos.
    pub servos: ServoReport,
    /// What the aircraft's systems tell by names of their own, as their last finished step
    /// left it, in the order of [`PowerOn::signals`](crate::PowerOn::signals). `None`
    /// where there is nothing to tell: a sensor without power gives no value. The set's own
    /// controls follow, as the crew has them at this step. Empty in an aircraft without
    /// systems for a set without controls.
    pub signals: &'a [Option<f64>],
    /// The instant of the systems' last step, which found the aircraft as it was then; `None`
    /// in an aircraft without systems. They step at a period of their own, so their signals can
    /// stand while the set steps on. It says nothing of the set's own controls, which are
    /// always of this step.
    pub signals_at: Option<SimInstant>,
}

/// What an attitude and heading reference measures. It goes by gyroscopes, accelerometers
/// and the Earth's field and knows no position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attitude {
    /// The rotation from the aircraft's axes, forward, right and down, to level ones, toward
    /// magnetic north, to the right of it and down.
    pub body_to_level: DQuat,
    /// How fast the aircraft turns about its own axes, forward, right and down, rad/s.
    pub rates_body_rad_s: DVec3,
    /// Specific force at the accelerometers, body forward, right and down, m/s², where the
    /// aircraft has them.
    pub specific_force_m_s2: Option<DVec3>,
}

/// What a pitot-static system and a temperature probe measure. The airspeed and the Mach
/// number are the reader's to work out, by the law of compressible flow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirData {
    /// Pressure at the static port, pascals.
    pub static_pa: Option<f64>,
    /// What the pitot probe has above that at the static port, pascals. It has the error of
    /// the aircraft's ports in it, so the airspeed that belongs to it is the indicated one.
    pub impact_pa: Option<f64>,
    /// Temperature of the still air outside, kelvin. A probe on a fast aircraft is warmer.
    pub temperature_k: Option<f64>,
}

/// What there is for a standby instrument to measure. It has sensors of its own: what the
/// primary ones err by is not in here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StandbyReadings {
    /// How the aircraft it is bolted to moves.
    pub motion: VehicleState,
    /// Specific force on it, body forward, right and down, m/s².
    pub specific_force_m_s2: Option<DVec3>,
    /// The air at its ports.
    pub air: Option<AirData>,
}
