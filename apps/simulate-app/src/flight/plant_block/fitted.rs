//! The systems of the aircraft flown, aboard the plant.
//!
//! They step on whole steps of the flight model, between the hands of the crew and the
//! model's properties, and go back with the plant when a flight is taken back. In an
//! aircraft that nobody equips with systems the plant steps as if there were no such file.

mod asked;
mod crew;
mod flap;
mod refusal;
mod saved;
mod switchgear;
mod told;
mod trim;

use std::sync::Arc;

use sim_aircraft_systems::{
    AirAround, Checklist, Cockpit, Effects, Installation, Positions, SystemsInput,
};
use sim_atmosphere::AtmosphereSample;
use sim_avionics_bay::{Fault, Signal};
use sim_core::{
    AntiIceControls, BlockError, ControlInputs, CrewAction, CrewStationPort, IcingEffects,
    JsbsimFdmBlock, SimInstant, TickSpan,
};
use tracing::debug;

use super::PlantBlock;
use crate::error::AppSimError;
use asked::Asking;
use crew::Unseen;
pub use refusal::SystemsError;
use refusal::model_refused;
use saved::FaultSwitch;
pub(super) use saved::SavedSystems;

/// The systems of the aircraft flown, with the cockpit they are worked from.
pub struct Fitted {
    aircraft: String,
    cockpit: Arc<Cockpit>,
    checklists: Arc<[Checklist]>,
    signals: Arc<[Signal]>,
    flap: Option<flap::Feedback>,
    trim: Option<trim::Feedback>,
    panel: switchgear::Panel,
    takes: Arc<[Signal]>,
    /// Steps of the flight model in one step of the systems.
    every: u64,
    /// What the systems' last step stated.
    effects: Effects,
    live: SavedSystems,
}

/// How many steps of a flight model that steps every `model` make one step of systems
/// that step every `systems`.
fn steps_in(systems: TickSpan, model: TickSpan) -> Result<u64, SystemsError> {
    let every = match (systems.ticks_u128(), model.ticks_u128()) {
        (0, _) | (_, 0) => None,
        (long, short) if long.is_multiple_of(short) => u64::try_from(long / short).ok(),
        _ => None,
    };
    every.ok_or(SystemsError::Period {
        systems_s: systems.as_seconds(),
        model_s: model.as_seconds(),
    })
}

fn air_of(sample: &AtmosphereSample, true_airspeed_m_s: f64) -> AirAround {
    AirAround {
        temperature_k: sample.temperature_k,
        pressure_pa: sample.pressure_pa,
        density_kg_m3: sample.density_kg_m3,
        true_airspeed_m_s,
    }
}

impl Fitted {
    /// Every control and indicator of the cockpit.
    #[must_use]
    pub fn cockpit(&self) -> &Cockpit {
        &self.cockpit
    }

    /// The checklists of the aircraft.
    #[must_use]
    pub fn checklists(&self) -> &Arc<[Checklist]> {
        &self.checklists
    }

    /// Where each control stands, with everything the crew did up to the flight model's
    /// last step carried out.
    #[must_use]
    pub fn positions(&self) -> &Positions {
        &self.live.positions
    }

    /// Projected positions after replaying waiting actions and queued actions stamped
    /// at or before `up_to`, without advancing the simulation. An action the cockpit
    /// refuses moves nothing here, as it will move nothing when it is due.
    #[must_use]
    pub fn projected_positions(&self, up_to: SimInstant) -> Positions {
        let mut projected = self.live.positions.clone();
        for action in &self.live.waiting {
            let _refused = self.cockpit.carry_out(&mut projected, action);
        }
        let mut due: Vec<(SimInstant, usize, &CrewAction)> = self
            .live
            .queued_preview
            .iter()
            .enumerate()
            .filter(|(_, (at, _))| *at <= up_to)
            .map(|(idx, (at, action))| (*at, idx, action))
            .collect();
        due.sort_by_key(|(at, idx, _)| (*at, *idx));
        for (_, _, action) in due {
            let _refused = self.cockpit.carry_out(&mut projected, action);
        }
        projected
    }

    /// What an instructor can break, with what is broken now.
    #[must_use]
    pub fn faults(&self) -> Vec<Fault> {
        self.live.systems.faults()
    }

    /// Does in the cockpit what the systems stated, and keeps what they keep free of ice.
    fn take_effects(&mut self) {
        for effect in &self.effects.cockpit {
            if let Err(refused) = self.cockpit.apply(&mut self.live.positions, effect) {
                debug!(
                    aircraft = %self.aircraft,
                    ?effect,
                    %refused,
                    "the cockpit refused what the systems did in it"
                );
            }
        }
        self.live.protection = self.effects.protection;
    }

    /// Switches the faults whose instant has come.
    fn switch_faults(&mut self) {
        if self.live.faults.is_empty() {
            return;
        }
        let at = self.live.at;
        let (due, later): (Vec<FaultSwitch>, Vec<FaultSwitch>) =
            std::mem::take(&mut self.live.faults)
                .into_iter()
                .partition(|switch| switch.at <= at);
        self.live.faults = later;
        for switch in due {
            if !self.live.systems.switch_fault(&switch.id, switch.active) {
                debug!(aircraft = %self.aircraft, id = %switch.id, "the systems have no such fault");
            }
        }
    }

    /// One tick, ahead of the flight model's step: the faults and the crew's actions due by
    /// now, then a step of the systems when one is due. Returns whether they stepped.
    fn tick(
        &mut self,
        pilot: ControlInputs,
        model: &[f64],
        air: AirAround,
        ice: IcingEffects,
    ) -> bool {
        self.switch_faults();
        self.carry_out_due();
        let due = self.live.until_step == 0;
        if due {
            self.effects.clear();
            self.live.systems.step(
                &SystemsInput {
                    positions: &self.live.positions,
                    pilot,
                    model,
                    air,
                    ice,
                    asked: self.live.asked.given(),
                },
                &mut self.effects,
            );
            self.take_effects();
            let read = self.live.asked.by_avionics();
            self.live.unseen.systems_stepped(read);
            self.live.until_step = self.every.saturating_sub(1);
            self.live.stepped_at = self.live.at;
        } else {
            self.live.until_step = self.live.until_step.saturating_sub(1);
        }
        due
    }
}

impl PlantBlock {
    /// Puts the systems of `installation` aboard the aircraft `aircraft` at `now`, the
    /// flight's first instant, before anything steps and before avionics are switched on.
    /// The installation is checked, the properties it reads and sets are found in the
    /// flight model, and the systems begin on the model as it was set up and on the air
    /// around it; what they state then is held and done.
    ///
    /// # Errors
    ///
    /// [`AppSimError::Systems`] with the reason: an installation that does not hold
    /// together, a period that is no whole number of the flight model's steps, a property
    /// the model does not have, a value it does not take, or a signal the systems begin
    /// with that is not finite.
    pub fn fit(
        &mut self,
        aircraft: &str,
        installation: Installation,
        now: SimInstant,
    ) -> Result<(), AppSimError> {
        installation
            .check()
            .map_err(|err| SystemsError::from(err).refuses(aircraft))?;
        let Installation {
            cockpit,
            positions,
            checklists,
            wiring,
            signals,
            takes,
            mut systems,
        } = installation;
        let every =
            steps_in(systems.period(), self.plant.period()).map_err(|err| err.refuses(aircraft))?;
        match self.plant.open_fdm_mut() {
            Some(fdm) => fdm
                .wire(&wiring.read, &wiring.set)
                .map_err(|err| model_refused(err).refuses(aircraft))?,
            None if wiring.read.is_empty() && wiring.set.is_empty() => {}
            None => return Err(SystemsError::NoModel.refuses(aircraft)),
        }
        let (_, _, sample, tas_m_s) = self.air_around();
        let mut effects = Effects::for_wiring(&wiring);
        let none: &[f64] = &[];
        let asked = Asking::nothing(&takes);
        systems.begin(
            &SystemsInput {
                positions: &positions,
                pilot: ControlInputs::default(),
                model: self.plant.open_fdm().map_or(none, JsbsimFdmBlock::wired),
                air: air_of(&sample, tas_m_s),
                ice: self.latest_icing.get(),
                asked: asked.given(),
            },
            &mut effects,
        );
        let mut fitted = Fitted {
            aircraft: aircraft.to_owned(),
            flap: flap::Feedback::bind(aircraft, &signals),
            trim: trim::Feedback::bind(aircraft, &signals),
            panel: switchgear::Panel::bind(aircraft, &signals),
            cockpit,
            checklists,
            signals,
            takes,
            every,
            effects,
            live: SavedSystems {
                systems,
                positions,
                port: CrewStationPort::new(),
                faults: Vec::new(),
                unseen: Unseen::default(),
                waiting: Vec::new(),
                queued_preview: Vec::new(),
                at: now,
                until_step: 0,
                stepped_at: now,
                protection: AntiIceControls::default(),
                asked,
            },
        };
        if let Some(wrong) = fitted.told_wrong() {
            return Err(wrong.refuses(aircraft));
        }
        fitted.take_effects();
        if let Some(fdm) = self.plant.open_fdm_mut() {
            fdm.hold_wired(&fitted.effects.model)
                .map_err(|err| model_refused(err).refuses(aircraft))?;
        }
        self.fitted = Some(fitted);
        Ok(())
    }

    /// The systems of the aircraft; none in one that nobody equips with them.
    #[must_use]
    pub fn fitted(&self) -> Option<&Fitted> {
        self.fitted.as_ref()
    }

    /// Queues what the crew does at `at`, to be carried out at the first step of the
    /// flight model that begins at or after it. `false`, and nothing queued, in an
    /// aircraft without systems and for an instant that has passed.
    pub fn submit_work(&mut self, at: SimInstant, action: CrewAction) -> bool {
        let Some(fitted) = self.fitted.as_mut() else {
            return false;
        };
        match fitted.live.port.submit(at, action) {
            Ok(()) => {
                fitted.live.queued_preview.push((at, action));
                true
            }
            Err(err) => {
                debug!(aircraft = %fitted.aircraft, %err, "the crew's action was not taken");
                false
            }
        }
    }

    /// Queues the fault called `id` to be broken or mended at `at`. `false`, and nothing
    /// queued, when the systems have no fault of that name.
    pub fn queue_systems_fault(&mut self, at: SimInstant, id: &str, active: bool) -> bool {
        let Some(fitted) = self.fitted.as_mut() else {
            return false;
        };
        let known = fitted.faults().iter().any(|fault| fault.id == id);
        if known {
            fitted.live.faults.push(FaultSwitch {
                at,
                id: id.to_owned(),
                active,
            });
        }
        known
    }

    /// The systems as they are now, to keep with a snapshot of the plant.
    pub(super) fn saved_systems(&self) -> Option<SavedSystems> {
        self.fitted.as_ref().map(|fitted| fitted.live.clone())
    }

    /// Returns to the systems a snapshot kept. A snapshot is of the flight it was taken in,
    /// whose aircraft has systems from its first instant or never: one without systems
    /// leaves those of the plant as they are.
    pub(super) fn restore_systems(&mut self, saved: Option<&SavedSystems>) {
        if let (Some(fitted), Some(saved)) = (self.fitted.as_mut(), saved) {
            fitted.live = saved.clone();
        }
    }

    /// The flight model has flown the step the systems were ticked for: the next begins a
    /// period later.
    pub(super) fn systems_flown(&mut self) {
        if let Some(fitted) = self.fitted.as_mut() {
            fitted.live.at = fitted.live.at.advanced(self.plant.period());
        }
    }

    /// One tick of the systems, ahead of the flight model's step that begins now and with
    /// the air it flies in: what the crew did is carried out, the systems step when they
    /// are due, and what they state for the flight model is held from this step on.
    /// Returns what they keep free of ice; `None` in an aircraft without systems. A value
    /// asked by the avionics that cannot be, a signal told as a value that is not finite,
    /// and a value stated that the flight model does not take fail the step of the plant.
    pub(super) fn step_systems(
        &mut self,
        pilot: &ControlInputs,
        sample: &AtmosphereSample,
        tas_m_s: f64,
    ) -> Result<Option<AntiIceControls>, BlockError> {
        let Some(fitted) = self.fitted.as_mut() else {
            return Ok(None);
        };
        if let Some(wrong) = fitted.asked_wrong() {
            let refused = wrong.refuses(&fitted.aircraft);
            return Err(self.refuse(refused));
        }
        let none: &[f64] = &[];
        let model = self.plant.open_fdm().map_or(none, JsbsimFdmBlock::wired);
        let ice = self.latest_icing.get();
        let stepped = fitted.tick(*pilot, model, air_of(sample, tas_m_s), ice);
        let protection = fitted.live.protection;
        let wrong = if stepped {
            fitted.told_wrong().or_else(|| {
                let fdm = self.plant.open_fdm_mut()?;
                let held = fdm.hold_wired(&fitted.effects.model);
                held.err().map(model_refused)
            })
        } else {
            None
        };
        match wrong {
            None => Ok(Some(protection)),
            Some(wrong) => {
                let aircraft = fitted.aircraft.clone();
                Err(self.refuse(wrong.refuses(&aircraft)))
            }
        }
    }
}
