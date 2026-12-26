//! The systems of the aircraft flown: who builds them, how a flight gets them at its first
//! instant, and the hands of the crew on the controls of its cockpit.
//!
//! The systems themselves are aboard the plant and step with it. What is here is not part
//! of a flight's state: the makers, and which controls a finger or a key holds down at this
//! moment, which no rewind changes.

mod by_role;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;

use std::collections::BTreeSet;
use std::sync::Arc;

use sim_aircraft_systems::{ControlId, FlightStart, Place, Standing};
use sim_avionics_bay::{Fault, Signal};
use sim_cockpit_page::{CockpitView, Flown};
use sim_core::{ControlWork, CrewAction, EngineStartMode, SimInstant};
use tracing::info;

use super::Flight;
use super::avionics_bay::Desk;
use super::mode::{FreeSpawn, Mode};
use super::plant_block::{Fitted, PlantBlock, SystemsError};
use super::role_keys::RoleDriver;
use crate::equipment::SystemsMakers;
use crate::error::AppSimError;

/// What chance in an aircraft's systems is drawn from. It is the same in every flight, so
/// that a flight repeats.
const SYSTEMS_SEED: u64 = 0x5EED_0FA1_5C0C_A7A7;

/// Who builds the systems of aircraft, and the hands on the cockpit of the one flown.
#[derive(Default)]
pub(super) struct SystemsCrew {
    makers: SystemsMakers,
    /// The controls a finger or a key holds at a place that springs back.
    hands: BTreeSet<ControlId>,
    /// How many flights have begun.
    flights: u64,
    /// Role-based keyboard, button, and axis routing state.
    roles: RoleDriver,
    /// Timed pilot notice emitted when a role control is guarded or missing.
    role_notice: Option<(String, f64)>,
}

fn release_of(control: ControlId) -> CrewAction {
    CrewAction::WorkControl {
        panel_id: control.panel,
        control_id: control.control,
        work: ControlWork::Release,
    }
}

impl Flight {
    /// Has `makers` build the systems of the aircraft they know; the first that builds an
    /// aircraft equips it. A free flight on an aircraft that gets systems by that begins
    /// again, so that they are in it from its first instant.
    ///
    /// # Errors
    ///
    /// Returns why the flight could not begin again: an installation that cannot be flown
    /// refuses it, with the reason.
    pub(crate) fn equip_systems(&mut self, makers: SystemsMakers) -> Result<(), AppSimError> {
        self.systems.makers = makers;
        let flown = matches!(self.mode, Mode::Free { .. });
        if flown && self.systems_wanted().is_some() {
            self.respawn_free(self.free_spawn)
        } else {
            Ok(())
        }
    }

    /// The aircraft a free flight flies, if a pilot flies it here and a maker builds its
    /// systems, with the number of the first maker that does.
    fn systems_wanted(&self) -> Option<(usize, &str)> {
        let vehicle = self.preferred_vehicle;
        if !vehicle.hand_flown() || self.page.is_some() {
            return None;
        }
        let aircraft = self.vehicle_aircraft_id(vehicle)?;
        let mut makers = self.systems.makers.iter();
        let maker = makers.position(|maker| maker.builds(aircraft))?;
        Some((maker, aircraft))
    }

    /// Puts the systems of the aircraft in the free flight `mode`, which was just built
    /// from `spawn` and has not stepped. Nothing happens in an aircraft that no maker
    /// equips.
    pub(super) fn fit_systems(&self, mode: &mut Mode, spawn: FreeSpawn) -> Result<(), AppSimError> {
        let Some((maker, aircraft)) = self.systems_wanted() else {
            return Ok(());
        };
        let (Some(maker), Mode::Free { world, .. }) = (self.systems.makers.get(maker), mode) else {
            return Ok(());
        };
        let Some(session) = world.session_mut() else {
            return Ok(());
        };
        let cold = matches!(spawn, FreeSpawn::Ground { cold: true, .. });
        let start = FlightStart {
            engines: if cold {
                EngineStartMode::ColdAndDark
            } else {
                EngineStartMode::Running
            },
            airborne: !matches!(spawn, FreeSpawn::Ground { .. }),
            seed: SYSTEMS_SEED,
        };
        let installation = match self.tail_for(aircraft) {
            Some(tail) => maker.install_for_tail(&tail, &start),
            None => maker.install(aircraft, &start),
        }
        .map_err(|err| SystemsError::from(err).refuses(aircraft))?;
        let now = session.physics_time();
        session.block_mut().fit(aircraft, installation, now)?;
        info!(aircraft, "installed the systems of the aircraft");
        Ok(())
    }

    /// The systems of the aircraft flown.
    pub(super) fn fitted(&self) -> Option<&Fitted> {
        let Mode::Free { world, .. } = &self.mode else {
            return None;
        };
        world.session()?.block().fitted()
    }

    pub(super) fn plant_block_mut(&mut self) -> Option<&mut PlantBlock> {
        let Mode::Free { world, .. } = &mut self.mode else {
            return None;
        };
        Some(world.session_mut()?.block_mut())
    }

    /// The control called `name` in the cockpit of the aircraft flown, of its systems or its
    /// avionics.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the bench works controls by name, on native")
    )]
    #[must_use]
    pub fn control_called(&self, name: &str) -> Option<ControlId> {
        match self.bay.desk() {
            Some(desk) => desk.cockpit().find(name),
            None => self.fitted()?.cockpit().find(name),
        }
    }

    /// Where `control` stands, with everything the crew did up to the aircraft's last step
    /// carried out.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the bench reads the cockpit, on native")
    )]
    #[must_use]
    pub fn standing(&self, control: ControlId) -> Option<Standing> {
        let (_, positions) = self.cockpit_3d_state()?;
        positions.standing(control)
    }

    /// What the systems of the aircraft flown tell under `name`, as their last step left
    /// it. `None` in an aircraft without systems, for a name they do not tell, and where
    /// there is nothing to tell: a sensor without power gives no value.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the bench reads the signals, on native")
    )]
    #[must_use]
    pub fn signal(&self, name: &str) -> Option<f64> {
        self.fitted()?.signal(name)
    }

    /// The cockpit of the aircraft flown as its last step left it, to be drawn and worked,
    /// with its checklists; `None` in an aircraft without systems. Another flight begins
    /// with every start and restart and with every aircraft taken, and none when a flight
    /// is taken back in its history.
    #[must_use]
    pub fn cockpit_flown(&self) -> Option<Flown<'_>> {
        let fitted = self.fitted()?;
        Some(Flown {
            flight: self.systems.flights,
            view: CockpitView {
                cockpit: fitted.cockpit(),
                positions: fitted.positions(),
                signals: fitted.told_names(),
                told: fitted.told(),
            },
            lists: fitted.checklists(),
            now: self.now(),
        })
    }

    /// Every signal the systems of the aircraft flown tell, for the avionics switched on
    /// in it; none in an aircraft without systems.
    pub(super) fn told_names(&self) -> Arc<[Signal]> {
        let names = self.fitted().map(|fitted| Arc::clone(fitted.told_names()));
        names.unwrap_or_default()
    }

    /// Everything the systems of the aircraft flown take by name from the avionics
    /// switched on in it; nothing in an aircraft without systems.
    pub(super) fn taken_names(&self) -> Arc<[Signal]> {
        let names = self.fitted().map(|fitted| Arc::clone(fitted.takes()));
        names.unwrap_or_default()
    }

    /// What the systems of the aircraft flown tell, as their last step left it, in the
    /// order of [`told_names`](Self::told_names); nothing in an aircraft without systems.
    pub(super) fn told(&self) -> &[Option<f64>] {
        self.fitted().map(Fitted::told).unwrap_or_default()
    }

    /// The instant [`told`](Self::told) is of; `None` in an aircraft without systems.
    pub(super) fn told_at(&self) -> Option<SimInstant> {
        self.fitted().map(Fitted::told_at)
    }

    /// What the crew does in the cockpit, from the aircraft's next step on: the action is
    /// stamped for that step and queued in the aircraft. `false`, and nothing queued, in
    /// an aircraft without controls.
    pub fn work(&mut self, action: CrewAction) -> bool {
        self.work_at(self.now(), action)
    }

    /// What the crew does in the cockpit at `at`: carried out at the first step of the
    /// aircraft that begins at or after it. `false`, and nothing queued, in an aircraft
    /// without controls and for an instant that has passed.
    pub fn work_at(&mut self, at: SimInstant, action: CrewAction) -> bool {
        let taken = self.submit_work(at, action);
        if taken {
            self.note_hand(&action);
        }
        taken
    }

    /// Queues `action` with the avionics or the systems, whichever has the control.
    fn submit_work(&mut self, at: SimInstant, action: CrewAction) -> bool {
        if let CrewAction::WorkControl { panel_id, .. } = action
            && let Some(desk) = self.bay.desk_mut()
            && panel_id >= desk.first_panel()
        {
            return desk.submit(at, action);
        }
        self.plant_block_mut()
            .is_some_and(|block| block.submit_work(at, action))
    }

    /// Keeps whether a hand is on the control `action` works: it is while the control is
    /// put at a place that springs back, and is not once it is put elsewhere or let go.
    fn note_hand(&mut self, action: &CrewAction) {
        let CrewAction::WorkControl {
            panel_id,
            control_id,
            work,
        } = *action
        else {
            return;
        };
        let id = ControlId {
            panel: panel_id,
            control: control_id,
        };
        let holds = match work {
            ControlWork::ToDetent(place) => self
                .cockpit_3d_state()
                .and_then(|(cockpit, _)| cockpit.control(id))
                .is_some_and(|control| control.is_held(Place::Detent(place))),
            ControlWork::To(_) | ControlWork::Turn(_) | ControlWork::Release => false,
            ControlWork::Guard { .. } => return,
        };
        if holds {
            self.systems.hands.insert(id);
        } else {
            self.systems.hands.remove(&id);
        }
    }

    /// Takes every hand off the cockpit, as when a touch is cancelled, the window loses
    /// its focus or a menu takes the keys: every control that a hand held, or that stands
    /// at a place that springs back, is let go at the aircraft's next step.
    pub fn take_hands_off(&mut self) {
        let now = self.now();
        let role_releases = self.ask_roles(|roles, fitted| {
            let projected = fitted.projected_positions(now);
            roles.release_all_held(fitted.cockpit(), &projected)
        });
        for action in role_releases.into_iter().flatten() {
            let _ = self.work(action);
        }
        let mut loose = std::mem::take(&mut self.systems.hands);
        if let Some((cockpit, positions)) = self.cockpit_3d_state() {
            loose.extend(cockpit.held(&positions));
        }
        self.release(loose);
    }

    /// The flight was put back to an earlier moment, which may have a control held at a
    /// place that springs back whose release lies in the time that was dropped. Each such
    /// control that no hand holds now is let go at the aircraft's next step. What was
    /// restored is not changed, so a flight that a hand is still on repeats bit for bit.
    pub(super) fn release_unheld(&mut self) {
        let role_releases = self.ask_roles(|roles, fitted| {
            roles.release_unheld_after_rewind(fitted.cockpit(), fitted.positions())
        });
        let Some((cockpit, positions)) = self.cockpit_3d_state() else {
            return;
        };
        let mut held = cockpit.held(&positions);
        // A press of a key of the avionics may still wait for their next step.
        held.extend(self.bay.desk().into_iter().flat_map(Desk::pressed_next));
        let loose: Vec<ControlId> = held
            .into_iter()
            .filter(|control| !self.systems.hands.contains(control))
            .collect();
        for action in role_releases.into_iter().flatten() {
            let _ = self.work(action);
        }
        self.release(loose);
    }

    /// A new flight has no hand on anything.
    pub(super) fn forget_hands(&mut self) {
        self.systems.hands.clear();
        self.systems.flights = self.systems.flights.wrapping_add(1);
        self.systems.roles.reset();
        self.systems.role_notice = None;
    }

    fn release(&mut self, controls: impl IntoIterator<Item = ControlId>) {
        let at = self.now();
        for control in controls {
            self.submit_work(at, release_of(control));
        }
    }

    /// What an instructor can break in the systems of the aircraft flown, with what is
    /// broken now.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the bench lists the faults, on native")
    )]
    #[must_use]
    pub fn systems_faults(&self) -> Vec<Fault> {
        self.fitted().map(Fitted::faults).unwrap_or_default()
    }

    /// Breaks or mends the fault called `id` in the systems of the aircraft flown, from
    /// the aircraft's next step on. `false` when they have no fault of that name.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the bench switches the faults, on native")
    )]
    pub fn switch_systems_fault(&mut self, id: &str, active: bool) -> bool {
        let at = self.now();
        self.plant_block_mut()
            .is_some_and(|block| block.queue_systems_fault(at, id, active))
    }
}
