//! The reminder to change tanks.

use serde::{Deserialize, Serialize};

use super::settings::AlarmSetup;

/// What has passed since the crew was last reminded.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TankTimer {
    /// Time since the last reminder, or since the trip began, seconds.
    pub elapsed_s: f64,
    /// Fuel used in that time, gallons.
    pub used_gal: f64,
    flying: bool,
}

impl TankTimer {
    /// Goes on by `dt_s` with `used_gal` burnt in it. True when the crew is to be told.
    pub(super) fn step(
        &mut self,
        flying: bool,
        (dt_s, used_gal): (f64, f64),
        alarms: &AlarmSetup,
    ) -> bool {
        if !flying || !self.flying {
            // Every trip starts anew.
            if flying {
                self.reset();
            }
            self.flying = flying;
            return false;
        }
        self.elapsed_s += dt_s;
        self.used_gal += used_gal;
        let every_s = alarms.fuel_tank_min.map(|min| f64::from(min) * 60.0);
        let late = every_s.is_some_and(|every| self.elapsed_s >= every);
        let spent = alarms
            .fuel_tank_gal
            .is_some_and(|every| self.used_gal >= every);
        if late || spent {
            self.reset();
        }
        late || spent
    }

    fn reset(&mut self) {
        self.elapsed_s = 0.0;
        self.used_gal = 0.0;
    }
}
