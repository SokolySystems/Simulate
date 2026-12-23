//! The plans in memory.

use alloc::vec::Vec;

use crate::navdata::{NavDb, ProcedureKind};
use crate::refusal::{PlanRefusal, Refusal};

use super::command::{Here, PlanEdit, StoredCommand};
use super::{FlightPlan, Fms};

/// Plans the memory holds.
pub const MAX_STORED: usize = 50;

impl Fms {
    pub(super) fn stored_command(
        &mut self,
        command: StoredCommand,
        here: Here,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        match command {
            StoredCommand::New => self.keep(FlightPlan::default())?,
            StoredCommand::Save(name) => {
                self.free_for(name.as_deref(), None)?;
                let mut copy = self.plan.clone();
                copy.name = name.or(copy.name);
                self.keep(copy)?;
            }
            StoredCommand::Activate(index) => {
                let plan = self.stored.get(index).ok_or(Refusal::NoSuchPlan)?;
                let mut fresh = self.without_plan();
                fresh.plan = plan.clone();
                fresh.plan.look_up_again(db);
                *self = fresh;
                self.settle(None, None, here, db);
            }
            StoredCommand::Edit(index, edit) => {
                if let PlanEdit::Name(name) = &edit {
                    self.free_for(name.as_deref(), Some(index))?;
                }
                self.remember_entered(&edit);
                let plan = self.stored.get_mut(index).ok_or(Refusal::NoSuchPlan)?;
                plan.edit(edit, db)?;
            }
            StoredCommand::Load {
                index,
                airport,
                key,
                transition,
            } => {
                let plan = self.stored.get_mut(index).ok_or(Refusal::NoSuchPlan)?;
                plan.load_chosen((airport, key, transition), db)?;
            }
            StoredCommand::Copy(index) => {
                let copy = self.stored.get(index).cloned();
                self.keep(copy.ok_or(Refusal::NoSuchPlan)?)?;
            }
            StoredCommand::Delete(index) => {
                self.stored.get(index).ok_or(Refusal::NoSuchPlan)?;
                self.stored.remove(index);
            }
            StoredCommand::DeleteAll => self.stored.clear(),
        }
        Ok(())
    }

    /// No stored plan but that at `index` has the name the pilot entered.
    fn free_for(&self, name: Option<&str>, index: Option<usize>) -> Result<(), Refusal> {
        let mut others = self.stored.iter().enumerate();
        let taken =
            |(at, plan): (usize, &FlightPlan)| Some(at) != index && plan.name.as_deref() == name;
        if name.is_some() && others.any(taken) {
            return Err(PlanRefusal::PlanExists.into());
        }
        Ok(())
    }

    pub(super) fn keep(&mut self, plan: FlightPlan) -> Result<(), Refusal> {
        if self.stored.len() >= MAX_STORED {
            return Err(Refusal::MemoryFull);
        }
        self.stored.push(plan);
        Ok(())
    }
}

impl FlightPlan {
    /// Takes its procedures out of the present database again, and leaves out those it no
    /// longer has. Returns whether any was left out.
    pub(in crate::suite) fn look_up_again(&mut self, db: &dyn NavDb) -> bool {
        let loaded: Vec<_> = self
            .procedures
            .iter()
            .map(|p| {
                (
                    p.kind,
                    (p.airport.clone(), p.key.clone(), p.transition.clone()),
                )
            })
            .collect();
        let mut lost = false;
        for (kind, chosen) in loaded {
            if self.load_chosen(chosen, db).is_err() {
                self.remove_procedure(kind);
                lost = true;
            }
        }
        lost
    }

    /// The approach in it.
    #[must_use]
    pub fn approach(&self) -> Option<&super::LoadedProcedure> {
        self.procedure(ProcedureKind::Approach)
    }
}
