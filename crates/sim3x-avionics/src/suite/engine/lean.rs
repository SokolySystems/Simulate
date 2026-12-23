//! Lean assist: finding the peak of each cylinder's exhaust temperature.

use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::sensed::{CYLINDERS, EngineSensors};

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
    /// Follows the temperature. A peak stays where it was found, however the mixture is
    /// changed afterward, until the temperature shows that it was none.
    fn follow(&mut self, now_f: f64) {
        if let Some(peak) = self.peak_f {
            if now_f > peak + FALSE_PEAK_F {
                *self = Self::default();
            }
            return;
        }
        let lowest = self.lowest_f.unwrap_or(now_f).min(now_f);
        self.lowest_f = Some(lowest);
        self.highest_f = self.highest_f.max(now_f);
        let rose = self.highest_f - lowest >= PEAK_RISE_F;
        if rose && self.highest_f - now_f >= PEAK_FALL_F {
            self.peak_f = Some(self.highest_f);
        }
    }
}

/// A cylinder that has peaked.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Peaked {
    cylinder: u8,
    /// The fuel flow the sensor gave as it did, gallons per hour.
    flow_gph: Option<f64>,
}

/// Lean assist.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LeanAssist {
    /// The cylinders.
    pub cylinders: [CylinderPeak; CYLINDERS],
    /// Those that have peaked, in the order they did.
    order: Vec<Peaked>,
}

impl LeanAssist {
    pub(super) fn follow(&mut self, sensors: &EngineSensors) {
        for (index, (cylinder, egt)) in (0_u8..).zip(self.cylinders.iter_mut().zip(sensors.egt_f)) {
            let Some(egt) = egt else { continue };
            let had = cylinder.peak_f.is_some();
            cylinder.follow(egt);
            match (had, cylinder.peak_f.is_some()) {
                (false, true) => self.order.push(Peaked {
                    cylinder: index,
                    flow_gph: sensors.fuel_flow_gph,
                }),
                (true, false) => self.order.retain(|peaked| peaked.cylinder != index),
                _ => {}
            }
        }
    }

    /// The first cylinder to peak.
    #[must_use]
    pub fn first(&self) -> Option<u8> {
        self.order.first().map(|peaked| peaked.cylinder)
    }

    /// The last cylinder to peak, once all have.
    #[must_use]
    pub fn last(&self) -> Option<u8> {
        let all = self.order.len() == CYLINDERS;
        self.order
            .last()
            .filter(|_| all)
            .map(|peaked| peaked.cylinder)
    }

    /// The fuel flow the sensor gave as the first cylinder peaked, gallons per hour.
    pub(super) fn flow_at_peak_gph(&self) -> Option<f64> {
        self.order.first()?.flow_gph
    }

    /// How far each cylinder is above its peak, Fahrenheit, of those that have peaked.
    #[must_use]
    pub fn above_peak_f(&self, sensors: &EngineSensors) -> [Option<f64>; CYLINDERS] {
        let mut above = [None; CYLINDERS];
        let now = self.cylinders.iter().zip(sensors.egt_f);
        for (above, (cylinder, egt)) in above.iter_mut().zip(now) {
            *above = egt.zip(cylinder.peak_f).map(|(egt, peak)| egt - peak);
        }
        above
    }

    /// The cylinder that is nearest to its own peak, and how far above it that is,
    /// Fahrenheit.
    #[must_use]
    pub fn nearest_peak(&self, sensors: &EngineSensors) -> Option<(usize, f64)> {
        self.above_peak_f(sensors)
            .into_iter()
            .enumerate()
            .filter_map(|(index, above)| Some((index, above?)))
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
    }
}
