//! The keys and knobs that the avionics brought into the cockpit, and the hands on them.
//!
//! They are controls like those of the aircraft's systems, worked by the same actions under
//! the same rules, but they belong to the avionics: they come and go with the set, stand in
//! its copies, and so go back with it when a flight is taken back. An aircraft has them
//! whether it has systems or not.

use std::sync::Arc;

use sim_aircraft_systems::{
    Cockpit, CockpitError, Control, ControlId, ControlKind, Detent, Panel, Positions, Travel,
};
use sim_avionics_bay::{PanelControl, PanelControlKind, PanelUse, Signal};
use sim_core::{ControlWork, CrewAction, SimInstant};
use tracing::{debug, warn};

use crate::flight::Flight;

/// The controls of one set of avionics.
#[derive(Debug, Clone)]
pub(in crate::flight) struct Desk {
    /// The panels of the set alone, one for each unit.
    own: Arc<Cockpit>,
    /// The aircraft's cockpit with the panels of the set after its own.
    whole: Arc<Cockpit>,
    /// The place in the whole cockpit of the set's first panel.
    first_panel: u16,
    /// What tells of each control, in the order the maker named them.
    signals: Arc<[Signal]>,
    /// Each control and what the keyboard uses it as, in the maker's order.
    named: Arc<[(ControlId, Option<PanelUse>)]>,
    positions: Positions,
    /// What the crew did and the avionics have not stepped with, in the order of the
    /// instants. A second move of a key waits here for the step after the one that saw the
    /// first, so that a press shorter than their period is not lost.
    queued: Vec<(SimInstant, CrewAction)>,
    /// The instant of the avionics' last step.
    stepped_at: Option<SimInstant>,
}

fn control_of(named: &PanelControl) -> Control {
    let (kind, travel) = match named.kind {
        PanelControlKind::Key => (
            ControlKind::Button,
            Travel::Detents {
                places: [("out", false), ("in", true)]
                    .map(|(name, springs_back)| Detent {
                        name: name.to_owned(),
                        springs_back,
                    })
                    .into(),
                rest: 0,
            },
        ),
        PanelControlKind::Knob => (ControlKind::Knob, Travel::Endless),
    };
    Control {
        id: named.id(),
        label: named.label.clone(),
        kind,
        travel,
        guard: None,
        lamps: Vec::new(),
        role: None,
        source: "the avionics installed".to_owned(),
    }
}

/// One panel for each unit in `controls`, and where each control is in them.
fn panels_of(controls: &[PanelControl]) -> Result<(Cockpit, Vec<ControlId>), CockpitError> {
    let count = |place: usize| u16::try_from(place).map_err(|_| CockpitError::TooMany);
    let mut cockpit = Cockpit::default();
    let mut ids = Vec::with_capacity(controls.len());
    for named in controls {
        let known = cockpit.panels.iter().position(|p| p.id == named.unit);
        let place = known.unwrap_or(cockpit.panels.len());
        if known.is_none() {
            cockpit.panels.push(Panel {
                id: named.unit.clone(),
                title: named.unit.replace('_', " "),
                ..Panel::default()
            });
        }
        if let Some(panel) = cockpit.panels.get_mut(place) {
            ids.push(ControlId {
                panel: count(place)?,
                control: count(panel.controls.len())?,
            });
            panel.controls.push(control_of(named));
        }
    }
    Ok((cockpit, ids))
}

impl Desk {
    /// The `controls` of a set beside those of the `aircraft`'s own cockpit, all at rest.
    ///
    /// # Errors
    ///
    /// [`CockpitError`] when the two are no cockpit together, as when a name stands twice.
    pub(super) fn new(controls: &[PanelControl], aircraft: &Cockpit) -> Result<Self, CockpitError> {
        let (own, ids) = panels_of(controls)?;
        let mut whole = aircraft.clone();
        let first_panel = u16::try_from(whole.panels.len()).map_err(|_| CockpitError::TooMany)?;
        whole.panels.extend(own.panels.iter().cloned());
        whole.check()?;
        let uses = controls.iter().map(|named| named.used_as);
        Ok(Self {
            positions: own.at_rest(),
            own: Arc::new(own),
            whole: Arc::new(whole),
            first_panel,
            signals: controls.iter().map(PanelControl::signal).collect(),
            named: ids.into_iter().zip(uses).collect(),
            queued: Vec::new(),
            stepped_at: None,
        })
    }

    /// The aircraft's cockpit with the controls of the set after its own.
    pub(in crate::flight) const fn cockpit(&self) -> &Arc<Cockpit> {
        &self.whole
    }

    /// Where every control of [`cockpit`](Self::cockpit) stands when those of the aircraft
    /// stand at `aircraft`.
    pub(in crate::flight) fn positions_after(&self, aircraft: &Positions) -> Positions {
        aircraft.followed_by(&self.positions)
    }

    /// The first panel of the set in the whole cockpit.
    pub(in crate::flight) const fn first_panel(&self) -> u16 {
        self.first_panel
    }

    /// The signals of the controls.
    pub(super) fn signals(&self) -> &[Signal] {
        &self.signals
    }

    /// The value of each of [`signals`](Self::signals) now.
    pub(super) fn told(&self) -> impl Iterator<Item = Option<f64>> + '_ {
        let standing = |id| self.positions.standing(id)?.at.along();
        self.named.iter().map(move |(id, _)| standing(*id))
    }

    /// The controls the keyboard uses, by their place in the whole cockpit.
    pub(in crate::flight) fn used(&self) -> impl Iterator<Item = (ControlId, PanelUse)> + '_ {
        let used =
            |(id, used_as): &(ControlId, Option<PanelUse>)| Some((self.outer(*id), (*used_as)?));
        self.named.iter().filter_map(used)
    }

    const fn outer(&self, id: ControlId) -> ControlId {
        ControlId {
            panel: id.panel.saturating_add(self.first_panel),
            control: id.control,
        }
    }

    /// Queues what the crew does at `at` with a control of the set, named by its place in the
    /// whole cockpit. `false`, and nothing queued, for an instant the avionics have stepped
    /// past.
    pub(in crate::flight) fn submit(&mut self, at: SimInstant, action: CrewAction) -> bool {
        let to_come = self.stepped_at.is_none_or(|stepped_at| at >= stepped_at);
        if to_come {
            let after = self.queued.partition_point(|(other, _)| *other <= at);
            self.queued.insert(after, (at, action));
        } else {
            debug!(?action, "the crew's action on the avionics came too late");
        }
        to_come
    }

    /// The keys that a hand has put in and the avionics have not stepped with, by their place
    /// in the whole cockpit.
    pub(in crate::flight) fn pressed_next(&self) -> Vec<ControlId> {
        let queued = self.queued.iter();
        let pressed = queued.filter_map(|(_, action)| match self.worked(action)? {
            (id, ControlWork::ToDetent(_)) => Some(self.outer(id)),
            _ => None,
        });
        pressed.collect()
    }

    /// Carries out what the crew did before `now`, when the avionics step. What was done with
    /// a key that they have not seen where it stands waits for the step after.
    ///
    /// A hand moves between two steps. What is stamped with the very instant of a step was
    /// done after it, by a crew that saw the flight standing there, and belongs to the next.
    pub(super) fn carry_out_due(&mut self, now: SimInstant) {
        let mut moved: Vec<ControlId> = Vec::new();
        for (at, action) in std::mem::take(&mut self.queued) {
            let Some((id, work)) = self.worked(&action) else {
                continue;
            };
            if at >= now || moved.contains(&id) {
                self.queued.push((at, action));
                continue;
            }
            let before = self.positions.detent(id);
            if let Err(refused) = self.own.work(&mut self.positions, id, work) {
                debug!(?action, %refused, "a control of the avionics refused the hand");
            } else if self.positions.detent(id) != before {
                moved.push(id);
            }
        }
        self.stepped_at = Some(now);
    }

    /// The control of the set that `action` works, by its place among the set's own.
    const fn worked(&self, action: &CrewAction) -> Option<(ControlId, ControlWork)> {
        match *action {
            CrewAction::WorkControl {
                panel_id,
                control_id,
                work,
            } if panel_id >= self.first_panel => {
                let id = ControlId {
                    panel: panel_id - self.first_panel,
                    control: control_id,
                };
                Some((id, work))
            }
            _ => None,
        }
    }
}

impl Flight {
    /// The desk of a set with these `controls` in the aircraft flown. A set whose controls
    /// cannot stand beside those of the aircraft is switched on without any.
    pub(super) fn desk_for(&self, controls: &[PanelControl]) -> Option<Desk> {
        if controls.is_empty() {
            return None;
        }
        let none = Cockpit::default();
        let aircraft = self.fitted().map_or(&none, |fitted| fitted.cockpit());
        match Desk::new(controls, aircraft) {
            Ok(desk) => Some(desk),
            Err(err) => {
                warn!(%err, "the controls of the avionics cannot be put into the cockpit");
                None
            }
        }
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests;
