//! The errors of a second and further unit of each sensor.

use super::noise::NoiseStream;
use super::{SENSOR_SEED, SensorErrors, SensorRealism};

/// What one more unit of each sensor errs by, beside those of the
/// [`OnboardSensorBus`](super::OnboardSensorBus): as much as they do, by chances of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitErrors {
    number: u8,
    realism: SensorRealism,
    noise: NoiseStream,
    errors: SensorErrors,
}

impl UnitErrors {
    /// The unit `number`, counted from the bus, which is zero. Its errors start settled.
    pub fn of_unit(number: u8, realism: SensorRealism) -> Self {
        let mut noise = NoiseStream::new(SENSOR_SEED.wrapping_add(u64::from(number)));
        let errors = SensorErrors::stationary(&realism.budget(), &mut noise);
        Self {
            number,
            realism,
            noise,
            errors,
        }
    }

    /// Goes on by `dt_s` seconds at `realism`, and from its seed when that is another one
    /// than before, as the bus does.
    pub fn step(&mut self, realism: SensorRealism, dt_s: f64) {
        if realism != self.realism {
            *self = Self::of_unit(self.number, realism);
        }
        self.errors = self.errors.step(&realism.budget(), dt_s, &mut self.noise);
    }

    /// The errors now.
    pub const fn current(&self) -> SensorErrors {
        self.errors
    }
}
