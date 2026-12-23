//! The health of the sensors and the engine, and the crew alerts it causes.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::aircraft::{BandKind, EngineLimits};
use crate::earth::wrap_180;
use crate::sensed::Sensed;

use super::alerts::AlertLevel;

/// Speed above which the engine is running, revolutions per minute.
const RUNNING_RPM: f64 = 500.0;

/// Whether the standby instrument stands in for a primary sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Reversion {
    /// The primary sensor works.
    #[default]
    Primary,
    /// The standby stands in.
    Standby,
    /// Neither works.
    Failed,
}

/// The health of the sensors.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Status {
    /// Air data.
    pub air: Reversion,
    /// Attitude and heading.
    pub attitude: Reversion,
    /// Quantities the primary sensors and the standby disagree about.
    pub miscompares: Vec<String>,
}

fn choose<T>(primary: &mut Option<T>, standby: Option<T>) -> Reversion {
    if primary.is_some() {
        return Reversion::Primary;
    }
    *primary = standby;
    if primary.is_some() {
        Reversion::Standby
    } else {
        Reversion::Failed
    }
}

impl Status {
    /// Lets the standby stand in for what the primary sensors do not give, and compares
    /// the two where both do.
    pub(super) fn stand_in(&mut self, sensed: &mut Sensed) {
        let standby = sensed.standby.unwrap_or_default();
        self.miscompares.clear();
        let mut compare = |name: &str, apart: f64, limit: f64| {
            if apart.abs() > limit {
                self.miscompares.push(name.to_owned());
            }
        };
        if let (Some(a), Some(b)) = (sensed.attitude, standby.attitude) {
            let apart = (a.pitch_deg - b.pitch_deg)
                .abs()
                .max(wrap_180(a.roll_deg - b.roll_deg).abs());
            compare("ATT", apart, 6.0);
            if let (Some(a), Some(b)) = (a.heading_deg, b.heading_deg) {
                compare("HDG", wrap_180(a - b), 10.0);
            }
        }
        if let (Some(a), Some(b)) = (sensed.air, standby.air) {
            compare("IAS", a.ias_kt - b.ias_kt, 10.0);
            compare("ALT", a.pressure_alt_ft - b.pressure_alt_ft, 200.0);
        }
        self.air = choose(&mut sensed.air, standby.air);
        self.attitude = choose(&mut sensed.attitude, standby.attitude);
    }

    /// The crew alerts whose causes hold now.
    pub(super) fn causes(
        &self,
        sensed: &Sensed,
        limits: &EngineLimits,
        protected: bool,
    ) -> Vec<(&'static str, AlertLevel)> {
        use AlertLevel::{Advisory, Caution, Warning};
        let mut causes = Vec::new();
        let engine = &sensed.engine;
        let running = engine.rpm.is_some_and(|rpm| rpm > RUNNING_RPM);
        let bad = |gauge: &crate::aircraft::Gauge, value: Option<f64>| {
            value.is_some_and(|value| gauge.judge(value) == BandKind::Warning)
        };
        if running && bad(&limits.oil_pressure, engine.oil_psi) {
            causes.push(("OIL PRESS", Warning));
        }
        if bad(&limits.oil_temperature, engine.oil_f) {
            causes.push(("OIL TEMP", Warning));
        }
        if running && bad(&limits.volts, engine.volts) {
            let low = engine.volts.is_some_and(|volts| volts < 27.0);
            causes.push((if low { "LOW VOLTS" } else { "HIGH VOLTS" }, Warning));
        }
        for (name, tank) in [
            ("L FUEL LOW", engine.fuel_left_gal),
            ("R FUEL LOW", engine.fuel_right_gal),
        ] {
            if tank.is_some_and(|gal| limits.fuel.judge(gal) != BandKind::Normal) {
                causes.push((name, Caution));
            }
        }
        match self.attitude {
            Reversion::Primary => {}
            Reversion::Standby => causes.push(("AHRS REVERT", Caution)),
            Reversion::Failed => causes.push(("AHRS FAIL", Caution)),
        }
        match self.air {
            Reversion::Primary => {}
            Reversion::Standby => causes.push(("ADC REVERT", Caution)),
            Reversion::Failed => causes.push(("ADC FAIL", Caution)),
        }
        if !protected {
            causes.push(("ESP OFF", Advisory));
        }
        causes
    }
}
