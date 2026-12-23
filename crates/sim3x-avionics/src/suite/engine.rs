//! What the engine monitor works out: power, the fuel computer and the hours.

mod lean;

pub use lean::{CylinderPeak, LeanAssist};

use serde::{Deserialize, Serialize};

use crate::aircraft::{Aircraft, EngineLimits};
use crate::refusal::Refusal;
use crate::sensed::EngineSensors;

/// Speed above which the engine is running, revolutions per minute.
pub(super) const RUNNING_RPM: f64 = 400.0;
/// Oil pressure that closes the switch of the hour meter, pounds per square inch.
const HOUR_METER_PSI: f64 = 20.0;
/// Fuel flow below which it says nothing about how long the fuel lasts, gallons per hour.
const LEAST_FLOW_GPH: f64 = 0.5;
/// Corrections of the fuel flow sensor that can be true of one.
const BELIEVABLE_FACTOR: core::ops::RangeInclusive<f64> = 0.5..=2.0;

/// What the monitor keeps while the power is off.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EngineLog {
    /// Fuel remaining by the fuel computer, gallons, once it has been set.
    pub fuel_remaining_gal: Option<f64>,
    /// Fuel used since the last reset, gallons.
    pub fuel_used_gal: f64,
    /// Correction of the fuel flow sensor, one when none.
    pub flow_factor: f64,
    /// Hours the engine has turned.
    pub tach_h: f64,
    /// Hours the aircraft has been in use.
    pub total_h: f64,
}

impl EngineLog {
    /// Its values are such as a monitor writes: what kept it may have damaged it.
    pub(super) fn is_sound(&self) -> bool {
        let kept = [
            self.fuel_remaining_gal.unwrap_or_default(),
            self.fuel_used_gal,
            self.flow_factor,
            self.tach_h,
            self.total_h,
        ];
        kept.iter().all(|value| value.is_finite() && *value >= 0.0)
    }
}

/// The engine monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineMonitor {
    /// Power as a fraction of the rated power.
    pub power: Option<f64>,
    /// Fuel remaining by the fuel computer, gallons; none until it has been
    /// [set](Self::fuel_set).
    pub fuel_remaining_gal: f64,
    /// The fuel computer has been told what is in the tanks.
    pub fuel_set: bool,
    /// Fuel used since the last reset, gallons.
    pub fuel_used_gal: f64,
    /// Correction of the fuel flow sensor, one when none.
    pub flow_factor: f64,
    /// Lean assist, while it is on.
    pub lean: Option<LeanAssist>,
    /// Hours the engine has turned.
    pub tach_h: f64,
    /// Hours the aircraft has been in use.
    pub total_h: f64,
}

impl Default for EngineMonitor {
    fn default() -> Self {
        Self {
            power: None,
            fuel_remaining_gal: 0.0,
            fuel_set: false,
            fuel_used_gal: 0.0,
            flow_factor: 1.0,
            lean: None,
            tach_h: 0.0,
            total_h: 0.0,
        }
    }
}

/// Something the pilot does to the engine monitor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EngineCommand {
    /// Sets the fuel remaining, gallons.
    FuelRemaining(f64),
    /// Sets the fuel used, gallons.
    FuelUsed(f64),
    /// The tanks were filled.
    FuelFull,
    /// The tanks were filled to the tabs.
    FuelTabs,
    /// Zeroes the fuel used.
    ResetUsed,
    /// The fuel really used was this, gallons: corrects the flow sensor.
    CalibrateFlow(f64),
    /// Corrects the flow sensor by this part of what it gives, zero for none.
    AdjustFlow(f64),
    /// Turns lean assist on or off.
    LeanAssist(bool),
}

/// Power from the published relation of a four-stroke engine: proportional to its speed
/// and, less a friction allowance, to the pressure it breathes.
fn power(limits: &EngineLimits, rpm: f64, manifold_inhg: f64) -> f64 {
    if rpm < RUNNING_RPM {
        return 0.0;
    }
    let breathing = ((manifold_inhg - 6.0) / (28.6 - 6.0)).max(0.0);
    (rpm / limits.rated_rpm * breathing).clamp(0.0, 1.2)
}

/// `value`, if it is a number at all.
fn number(value: f64) -> Result<f64, Refusal> {
    value
        .is_finite()
        .then_some(value)
        .ok_or(Refusal::ValueOutOfRange)
}

impl EngineMonitor {
    pub(super) fn step(
        &mut self,
        sensors: &EngineSensors,
        limits: &EngineLimits,
        airborne: bool,
        dt_s: f64,
    ) {
        self.power = sensors
            .rpm
            .zip(sensors.manifold_inhg)
            .map(|(rpm, map)| power(limits, rpm, map));
        let hours = dt_s / 3_600.0;
        let burnt = self.flow_gph(sensors).unwrap_or(0.0) * hours;
        self.fuel_used_gal += burnt;
        self.fuel_remaining_gal = (self.fuel_remaining_gal - burnt).max(0.0);
        if sensors.rpm.is_some_and(|rpm| rpm > 0.0) {
            self.tach_h += hours;
        }
        if airborne || sensors.oil_psi.is_some_and(|psi| psi >= HOUR_METER_PSI) {
            self.total_h += hours;
        }
        if let Some(lean) = &mut self.lean {
            lean.follow(sensors);
        }
    }

    /// What is to be kept while the power is off.
    #[must_use]
    pub fn log(&self) -> EngineLog {
        EngineLog {
            fuel_remaining_gal: self.fuel_remaining(),
            fuel_used_gal: self.fuel_used_gal,
            flow_factor: self.flow_factor,
            tach_h: self.tach_h,
            total_h: self.total_h,
        }
    }

    /// Goes on from what was kept.
    pub fn restore(&mut self, log: &EngineLog) {
        self.fuel_remaining_gal = log.fuel_remaining_gal.unwrap_or(0.0);
        self.fuel_set = log.fuel_remaining_gal.is_some();
        self.fuel_used_gal = log.fuel_used_gal;
        self.flow_factor = log.flow_factor;
        self.tach_h = log.tach_h;
        self.total_h = log.total_h;
    }

    /// Fuel remaining by the fuel computer, gallons, once it has been set.
    #[must_use]
    pub fn fuel_remaining(&self) -> Option<f64> {
        self.fuel_set.then_some(self.fuel_remaining_gal)
    }

    /// Fuel flow after the pilot's calibration, gallons per hour.
    #[must_use]
    pub fn flow_gph(&self, sensors: &EngineSensors) -> Option<f64> {
        sensors.fuel_flow_gph.map(|flow| flow * self.flow_factor)
    }

    /// Fuel flow as the first cylinder peaked, gallons per hour.
    #[must_use]
    pub fn flow_at_peak_gph(&self) -> Option<f64> {
        let flow = self.lean.as_ref()?.flow_at_peak_gph()?;
        Some(flow * self.flow_factor)
    }

    /// Fuel used by the flow sensor without its correction, gallons.
    #[must_use]
    pub fn fuel_estimated_gal(&self) -> f64 {
        self.fuel_used_gal / self.flow_factor
    }

    /// Time the fuel lasts at the present flow, hours.
    #[must_use]
    pub fn endurance_h(&self, sensors: &EngineSensors) -> Option<f64> {
        let flow = self
            .flow_gph(sensors)
            .filter(|flow| *flow > LEAST_FLOW_GPH)?;
        Some(self.fuel_remaining()? / flow)
    }

    /// Distance the fuel lasts for in still air at `tas_kt`, nautical miles.
    #[must_use]
    pub fn still_air_range_nm(&self, sensors: &EngineSensors, tas_kt: f64) -> Option<f64> {
        Some(self.endurance_h(sensors)? * tas_kt)
    }

    fn set_fuel(&mut self, gal: f64) {
        self.fuel_remaining_gal = gal;
        self.fuel_set = true;
    }

    /// Corrects the flow sensor, and the fuel used as if it had been so from the start.
    fn correct_flow(&mut self, factor: f64) -> Result<(), Refusal> {
        if !BELIEVABLE_FACTOR.contains(&factor) {
            return Err(Refusal::ValueOutOfRange);
        }
        self.fuel_used_gal = self.fuel_estimated_gal() * factor;
        self.flow_factor = factor;
        Ok(())
    }

    pub(super) fn command(
        &mut self,
        command: EngineCommand,
        aircraft: &Aircraft,
    ) -> Result<(), Refusal> {
        match command {
            EngineCommand::FuelRemaining(gal) => {
                self.set_fuel(number(gal)?.clamp(0.0, aircraft.fuel_capacity_gal));
            }
            EngineCommand::FuelUsed(gal) => self.fuel_used_gal = number(gal)?.max(0.0),
            EngineCommand::FuelFull => self.set_fuel(aircraft.fuel_capacity_gal),
            EngineCommand::FuelTabs => self.set_fuel(aircraft.fuel_tabs_gal),
            EngineCommand::ResetUsed => self.fuel_used_gal = 0.0,
            EngineCommand::CalibrateFlow(actual) => {
                return self.correct_flow(number(actual)? / self.fuel_estimated_gal());
            }
            EngineCommand::AdjustFlow(part) => return self.correct_flow(1.0 + number(part)?),
            EngineCommand::LeanAssist(on) => self.lean = on.then(LeanAssist::default),
        }
        Ok(())
    }
}
