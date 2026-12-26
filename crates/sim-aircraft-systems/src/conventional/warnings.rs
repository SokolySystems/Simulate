//! MM 31-50-00 Table 201, §7-20, 25, 32, 35 and 45.

use sim_core::TICKS_PER_SECOND as SECOND;
use sim_core::analog::auxiliary::{Switches, Warnings};

/// Assume one flash per second, equal on and off. Phase starts on.
fn flash(age: u64) -> bool {
    age % SECOND < SECOND / 2
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Circuit {
    age: u64,
}

impl Circuit {
    fn lit(&mut self, active: bool, dt: u64) -> bool {
        self.age = if active {
            self.age.saturating_add(dt)
        } else {
            0
        };
        active && (self.age >= 10 * SECOND || flash(self.age))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Side {
    low_ticks: u64,
    fuel: Circuit,
    vacuum: Circuit,
}

impl Side {
    fn fuel(&mut self, gross: Option<f64>, fault: bool, dt: u64) -> bool {
        // §7-25 says fuel in the tank. The installed scales include unusable fuel.
        if !fault && gross.is_some_and(|gal| gal < 5.) {
            let before = self.low_ticks;
            self.low_ticks = before.saturating_add(dt);
            let delay = 60 * SECOND;
            let after_delay = self.low_ticks.saturating_sub(delay).min(dt);
            self.fuel.lit(self.low_ticks > delay, after_delay)
        } else {
            self.low_ticks = 0;
            self.fuel.lit(fault, dt)
        }
    }
}

/// Independent warning and test timers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Lamps {
    sides: [Side; 2],
    oil: Circuit,
    volts: Circuit,
    test_ticks: u64,
}

impl Lamps {
    /// Evaluate the lit segments after advancing all the timers.
    pub(super) fn step(
        &mut self,
        dt: u64,
        switches: Switches,
        bus: Option<f64>,
        pressure: Option<f64>,
        pumps: [Option<f64>; 2],
        tanks: [Option<f64>; 2],
    ) -> Warnings {
        let Some(volts) = bus else {
            *self = Self::default();
            return Warnings::default();
        };
        let [left, right] = &mut self.sides;
        let [lp, rp] = pumps;
        let [lt, rt] = tanks;
        let [lf, rf] = switches.failed_senders;
        let normal = Warnings {
            fuel: [left.fuel(lt, lf, dt), right.fuel(rt, rf, dt)],
            vacuum: [
                left.vacuum.lit(lp.is_some_and(|p| p < 3.), dt),
                right.vacuum.lit(rp.is_some_and(|p| p < 3.), dt),
            ],
            oil: self.oil.lit(pressure.is_some_and(|p| p < 20.), dt),
            volts: self.volts.lit(volts < 24.5, dt),
            dim: switches.dim,
        };
        if !switches.test {
            self.test_ticks = 0;
            return normal;
        }
        // Testing the bulbs does not restart or acknowledge the warning circuits.
        self.test_ticks = self.test_ticks.saturating_add(dt);
        let on = flash(self.test_ticks);
        Warnings {
            fuel: [on; 2],
            vacuum: [on; 2],
            oil: on,
            volts: on,
            dim: false,
        }
    }
}
