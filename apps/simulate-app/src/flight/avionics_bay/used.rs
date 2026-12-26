//! The controls of the avionics that a key of the keyboard works.

use sim_aircraft_systems::{ControlId, Travel};
use sim_avionics_bay::PanelUse;
use sim_core::{ControlWork, CrewAction};

use super::Desk;
use crate::flight::Flight;

impl Desk {
    /// The first control used as `used_as` that turns without an end, or is pressed, as the
    /// key wants to work it.
    fn used_as(&self, used_as: PanelUse, turns: bool) -> Option<ControlId> {
        let fits = |id| {
            let control = self.cockpit().control(id);
            control.is_some_and(|control| matches!(control.travel, Travel::Endless) == turns)
        };
        let mut all = self.used().filter(|(_, other)| *other == used_as);
        all.find_map(|(id, _)| fits(id).then_some(id))
    }

    /// The softkey `number` of the unit the crew points at if that one has softkeys, else of
    /// the first unit that has it.
    fn softkey(&self, number: u8, pointed: Option<&str>) -> Option<ControlId> {
        let panels = &self.cockpit().panels;
        let unit = |id: ControlId| panels.get(usize::from(id.panel)).map(|panel| &panel.id);
        let there = self.used().filter(|(id, used_as)| {
            matches!(used_as, PanelUse::Softkey(_)) && unit(*id).map(String::as_str) == pointed
        });
        let wanted = |(id, used_as)| (used_as == PanelUse::Softkey(number)).then_some(id);
        let there: Vec<_> = there.collect();
        if there.is_empty() {
            self.used_as(PanelUse::Softkey(number), false)
        } else {
            there.into_iter().find_map(wanted)
        }
    }
}

impl Flight {
    /// Does with the control that the avionics installed use as `used_as` what a key of the
    /// keyboard asks: turns it by `clicks`, or presses it once without them. `false` when
    /// they have no such control.
    pub(crate) fn work_used(&mut self, used_as: PanelUse, clicks: Option<i32>) -> bool {
        let desk = self.bay.desk();
        let Some(id) = desk.and_then(|desk| desk.used_as(used_as, clicks.is_some())) else {
            return false;
        };
        match clicks {
            Some(clicks) => self.work_control(id, ControlWork::Turn(clicks)),
            None => {
                self.hold_key(id, true);
                self.hold_key(id, false);
            }
        }
        true
    }

    /// The softkey `number` of the avionics installed, of the unit `pointed` at if that has
    /// softkeys.
    pub(crate) fn softkey(&self, number: u8, pointed: Option<&str>) -> Option<ControlId> {
        self.bay.desk()?.softkey(number, pointed)
    }

    /// Holds the key `id` of the avionics in, or lets go of it.
    pub(crate) fn hold_key(&mut self, id: ControlId, held: bool) {
        let work = if held {
            ControlWork::ToDetent(1)
        } else {
            ControlWork::Release
        };
        self.work_control(id, work);
    }

    fn work_control(&mut self, id: ControlId, work: ControlWork) {
        self.work(CrewAction::WorkControl {
            panel_id: id.panel,
            control_id: id.control,
            work,
        });
    }
}
