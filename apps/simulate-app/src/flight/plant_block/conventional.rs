//! The optional conventional panel samples every accepted physics step,
//! including steps inside one catch-up frame. Switching to the glass panel
//! suspends this installation without losing its mechanical counters.

use std::cell::Cell;

use sim_aircraft_systems::conventional::Bank;
use sim_core::TickSpan;
use sim_core::analog::auxiliary::Buttons;

use super::PlantBlock;

/// State retained even when this panel is temporarily deselected.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Installation {
    active: bool,
    bank: Bank,
    tapped: Cell<Buttons>,
}

impl PlantBlock {
    /// Keep a press visible for one tick if both keyboard events occur
    /// between steps. The plant still receives the final switch positions.
    pub(super) fn capture_clock_tap(&self, next: Buttons) {
        if let Some(fitted) = self.bank.as_ref().filter(|f| f.active)
            && let Some(pending) = self.pending_system.get()
        {
            let before = pending.auxiliary.buttons;
            let mut tap = fitted.tapped.get();
            tap.environment |= before.environment && !next.environment;
            tap.select |= before.select && !next.select;
            tap.control |= before.control && !next.control;
            fitted.tapped.set(tap);
        }
    }

    /// Discard pending input along with the other queued controls on restore.
    pub(super) fn clear_clock_tap(&self) {
        if let Some(fitted) = self.bank.as_ref() {
            fitted.tapped.take();
        }
    }

    /// Initialize the selected instruments at the current instant.
    pub(in crate::flight) fn fit_bank(&mut self, active: bool) {
        if !active {
            if let Some(fitted) = self.bank.as_mut() {
                fitted.active = false;
                fitted.tapped.take();
            }
            return;
        }
        if self.engine_bank().is_some() {
            return;
        }
        if let Some(sys) = self.plant.system_controls() {
            let fitted = self.bank.get_or_insert_with(Box::default);
            fitted.active = true;
            fitted.bank.step(
                TickSpan::from_ticks(0),
                &self.plant.articulation(0.).gauges,
                &sys,
                Some(self.utc.unix_seconds()),
            );
        }
    }

    /// Advance the fitted instruments once after the plant.
    pub(super) fn step_bank(&mut self) {
        if let Some(fitted) = self.bank.as_mut()
            && fitted.active
            && let Some(mut sys) = self.plant.system_controls()
        {
            let tap = fitted.tapped.take();
            let keys = &mut sys.auxiliary.buttons;
            keys.environment |= tap.environment;
            keys.select |= tap.select;
            keys.control |= tap.control;
            fitted.bank.step(
                self.plant.period(),
                &self.plant.articulation(0.).gauges,
                &sys,
                Some(self.utc.unix_seconds()),
            );
        }
    }

    /// Active bank for display.
    pub(in crate::flight) fn engine_bank(&self) -> Option<&Bank> {
        self.bank.as_ref().filter(|f| f.active).map(|f| &f.bank)
    }
}
