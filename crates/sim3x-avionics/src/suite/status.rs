//! The health of the sensors and the engine, and the crew alerts it causes.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::aircraft::{BandKind, EngineLimits};
use crate::earth::wrap_180;
use crate::sensed::{Sensed, Standby};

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

/// What the attitude and heading reference works with besides its own sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AhrsInput {
    /// The satellite receiver's velocity.
    Gps,
    /// Airspeed.
    AirData,
    /// The magnetometer's field.
    Magnetometer,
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
    /// Quantities that cannot be compared, because one of the two does not give them.
    pub uncompared: Vec<String>,
    /// The primary attitude reference is finding its level.
    pub aligning: bool,
    /// What the attitude reference does not receive.
    pub lacking: Vec<AhrsInput>,
    /// A standby instrument is fitted: it has been heard since the power came on.
    has_standby: bool,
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
        self.aligning = sensed.aligning.is_some();
        self.depend(sensed);
        self.has_standby |= sensed.standby.is_some();
        let standby = sensed.standby.unwrap_or_default();
        self.compare(sensed, &standby);
        self.air = choose(&mut sensed.air, standby.air);
        self.attitude = choose(&mut sensed.attitude, standby.attitude);
    }

    /// The attitude reference corrects its gyroscopes with the satellite receiver, or with
    /// airspeed and the magnetometer together. Without either it has no attitude.
    fn depend(&mut self, sensed: &mut Sensed) {
        self.lacking.clear();
        let Some(attitude) = sensed.attitude else {
            return;
        };
        let inputs = [
            (AhrsInput::Gps, sensed.gps.is_some()),
            (AhrsInput::AirData, sensed.air.is_some()),
            (AhrsInput::Magnetometer, attitude.heading_deg.is_some()),
        ];
        let lacking = inputs.into_iter().filter(|(_, given)| !given);
        self.lacking.extend(lacking.map(|(input, _)| input));
        if self.lacking.contains(&AhrsInput::Gps) && self.lacking.len() > 1 {
            sensed.attitude = None;
        }
    }

    fn compare(&mut self, sensed: &Sensed, standby: &Standby) {
        self.miscompares.clear();
        self.uncompared.clear();
        if !self.has_standby {
            return;
        }
        let (a, b) = (sensed.attitude, standby.attitude);
        let level = a.zip(b).map(|(a, b)| {
            let bank = wrap_180(a.roll_deg - b.roll_deg).abs();
            (a.pitch_deg - b.pitch_deg).abs().max(bank)
        });
        let headings = [a, b].map(|attitude| attitude.and_then(|a| a.heading_deg));
        let [heading, other] = headings;
        let air = sensed.air.zip(standby.air);
        let apart = [
            ("ATT", level, 6.0),
            (
                "HDG",
                heading.zip(other).map(|(a, b)| wrap_180(a - b)),
                10.0,
            ),
            ("IAS", air.map(|(a, b)| a.ias_kt - b.ias_kt), 10.0),
            (
                "ALT",
                air.map(|(a, b)| a.pressure_alt_ft - b.pressure_alt_ft),
                200.0,
            ),
        ];
        for (name, apart, limit) in apart {
            match apart {
                None => self.uncompared.push(name.to_owned()),
                Some(apart) if apart.abs() > limit => self.miscompares.push(name.to_owned()),
                Some(_) => {}
            }
        }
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
        // A reference that is still finding its level has not failed.
        if self.aligning {
            causes.push(("AHRS ALIGN", Caution));
        } else if self.attitude != Reversion::Primary {
            causes.push(("AHRS FAIL", Caution));
        }
        if self.attitude == Reversion::Standby {
            causes.push(("AHRS REVERT", Caution));
        }
        if self.air != Reversion::Primary {
            causes.push(("ADC FAIL", Caution));
        }
        if self.air == Reversion::Standby {
            causes.push(("ADC REVERT", Caution));
        }
        if !protected {
            causes.push(("ESP OFF", Advisory));
        }
        causes
    }
}
