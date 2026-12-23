//! What the engine monitor works out: power, the fuel computer and lean assist.

use serde::{Deserialize, Serialize};

use crate::aircraft::{Aircraft, EngineLimits};
use crate::sensed::{CYLINDERS, EngineSensors};

/// Speed above which the engine is running, revolutions per minute.
const RUNNING_RPM: f64 = 400.0;
/// An exhaust temperature must rise this far before a peak can be found, Fahrenheit.
const PEAK_RISE_F: f64 = 15.0;
/// A peak is found once the temperature has fallen this far, Fahrenheit.
const PEAK_FALL_F: f64 = 7.0;
/// A temperature this far above a peak shows the peak was false, Fahrenheit.
const FALSE_PEAK_F: f64 = 100.0;

/// Lean assist for one cylinder.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CylinderPeak {
    lowest_f: Option<f64>,
    highest_f: f64,
    /// The peak found, Fahrenheit.
    pub peak_f: Option<f64>,
}

impl CylinderPeak {
    /// Follows the temperature; true when it has just peaked.
    fn follow(&mut self, now_f: f64) -> bool {
        if let Some(peak) = self.peak_f {
            if now_f > peak + FALSE_PEAK_F {
                *self = Self::default();
            } else if now_f > peak {
                self.peak_f = Some(now_f);
            }
            return false;
        }
        let lowest = self.lowest_f.unwrap_or(now_f).min(now_f);
        self.lowest_f = Some(lowest);
        self.highest_f = self.highest_f.max(now_f);
        let rose = self.highest_f - lowest >= PEAK_RISE_F;
        if rose && self.highest_f - now_f >= PEAK_FALL_F {
            self.peak_f = Some(self.highest_f);
            return true;
        }
        false
    }
}

/// Lean assist.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LeanAssist {
    /// The cylinders.
    pub cylinders: [CylinderPeak; CYLINDERS],
    /// The first cylinder to peak.
    pub first: Option<u8>,
    /// The last cylinder to peak, once all have.
    pub last: Option<u8>,
    /// Fuel flow as the first cylinder peaked, gallons per hour.
    pub flow_at_peak_gph: Option<f64>,
}

impl LeanAssist {
    fn follow(&mut self, sensors: &EngineSensors) {
        for (index, (cylinder, egt)) in (0_u8..).zip(self.cylinders.iter_mut().zip(sensors.egt_f)) {
            let Some(egt) = egt else { continue };
            if !cylinder.follow(egt) {
                continue;
            }
            if self.first.is_none() {
                self.first = Some(index);
                self.flow_at_peak_gph = sensors.fuel_flow_gph;
            }
            self.last = Some(index);
        }
        if self.cylinders.iter().any(|c| c.peak_f.is_none()) {
            self.last = None;
        }
    }
}

/// The engine monitor.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EngineMonitor {
    /// Power as a fraction of the rated power.
    pub power: Option<f64>,
    /// Fuel remaining by the fuel computer, gallons.
    pub fuel_remaining_gal: f64,
    /// Fuel used since the last reset, gallons.
    pub fuel_used_gal: f64,
    /// Correction of the fuel flow sensor, one when none.
    pub flow_factor: f64,
    /// Lean assist, while it is on.
    pub lean: Option<LeanAssist>,
    /// Hours the engine has run at its rated speed's pace.
    pub tach_h: f64,
    /// Hours the aircraft has flown.
    pub total_h: f64,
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

impl EngineMonitor {
    /// The monitor of an aircraft with full tanks.
    #[must_use]
    pub fn new(aircraft: &Aircraft) -> Self {
        Self {
            fuel_remaining_gal: aircraft.fuel_capacity_gal,
            flow_factor: 1.0,
            ..Self::default()
        }
    }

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
        let burnt = self.flow_gph(sensors).unwrap_or(0.0) * dt_s / 3_600.0;
        self.fuel_used_gal += burnt;
        self.fuel_remaining_gal = (self.fuel_remaining_gal - burnt).max(0.0);
        let hours = dt_s / 3_600.0;
        if let Some(rpm) = sensors.rpm.filter(|rpm| *rpm > RUNNING_RPM) {
            self.tach_h += hours * rpm / limits.rated_rpm;
        }
        if airborne {
            self.total_h += hours;
        }
        if let Some(lean) = &mut self.lean {
            lean.follow(sensors);
        }
    }

    /// Fuel flow after the pilot's calibration, gallons per hour.
    #[must_use]
    pub fn flow_gph(&self, sensors: &EngineSensors) -> Option<f64> {
        sensors.fuel_flow_gph.map(|flow| flow * self.flow_factor)
    }

    /// Time the fuel lasts at the present flow, hours.
    #[must_use]
    pub fn endurance_h(&self, sensors: &EngineSensors) -> Option<f64> {
        let flow = self.flow_gph(sensors)?;
        (flow > 0.5).then(|| self.fuel_remaining_gal / flow)
    }

    pub(super) fn command(&mut self, command: EngineCommand, aircraft: &Aircraft) {
        match command {
            EngineCommand::FuelRemaining(gal) => {
                self.fuel_remaining_gal = gal.clamp(0.0, aircraft.fuel_capacity_gal);
            }
            EngineCommand::FuelUsed(gal) => self.fuel_used_gal = gal.max(0.0),
            EngineCommand::FuelFull => self.fuel_remaining_gal = aircraft.fuel_capacity_gal,
            EngineCommand::FuelTabs => self.fuel_remaining_gal = aircraft.fuel_tabs_gal,
            EngineCommand::ResetUsed => self.fuel_used_gal = 0.0,
            EngineCommand::CalibrateFlow(actual) => {
                if self.fuel_used_gal > 0.1 && actual > 0.0 {
                    let correction = (actual / self.fuel_used_gal).clamp(0.5, 2.0);
                    self.flow_factor *= correction;
                    self.fuel_used_gal = actual;
                }
            }
            EngineCommand::LeanAssist(on) => self.lean = on.then(LeanAssist::default),
        }
    }
}
