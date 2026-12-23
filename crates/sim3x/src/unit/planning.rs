//! Which flight plan the windows on the screen work on.

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanEdit, StoredCommand};

use super::act::{PlanWindow, Popup};

/// A flight plan that is being worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Worked {
    /// The one that is flown.
    Active,
    /// One in memory, by its place in the list.
    Stored(usize),
}

impl Worked {
    /// The plan the topmost of `popups` works on: the one in memory whose window lies
    /// beneath it, else the active one.
    pub(crate) fn beneath(popups: &[Popup]) -> Self {
        let stored = popups.iter().rev().find_map(|popup| match popup {
            Popup::Plan(PlanWindow::Stored(index) | PlanWindow::Options(index)) => {
                Some(Self::Stored(*index))
            }
            _ => None,
        });
        stored.unwrap_or(Self::Active)
    }

    pub(crate) fn plan(self, suite: &Suite) -> Option<&FlightPlan> {
        match self {
            Self::Active => Some(&suite.fms.plan),
            Self::Stored(index) => suite.fms.stored.get(index),
        }
    }

    /// What asks the avionics for `edit` of it.
    pub(crate) fn edit(self, edit: PlanEdit) -> Command {
        Command::Plan(match self {
            Self::Active => PlanCommand::Edit(edit),
            Self::Stored(index) => PlanCommand::Stored(StoredCommand::Edit(index, edit)),
        })
    }
}
