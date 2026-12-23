//! The flight plan: its points, where they came from and the procedures in it.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::navdata::{
    AltitudeLimit, ApproachGuidance, FixRole, NavPoint, PointKind, ProcedureFix, ProcedureHead,
    ProcedureKind,
};

/// Where a point of the plan came from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PointOrigin {
    /// The pilot entered it.
    #[default]
    Pilot,
    /// An airway put it there.
    Airway(String),
    /// A terminal procedure put it there.
    Procedure(ProcedureKind),
}

/// A point of the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanPoint {
    /// The point.
    pub point: NavPoint,
    /// The altitude it is crossed at.
    pub limit: Option<AltitudeLimit>,
    /// What it is for in its procedure.
    pub role: FixRole,
    /// Where it came from.
    pub origin: PointOrigin,
}

impl PlanPoint {
    /// A point the pilot entered.
    #[must_use]
    pub const fn new(point: NavPoint) -> Self {
        Self {
            point,
            limit: None,
            role: FixRole::Enroute,
            origin: PointOrigin::Pilot,
        }
    }
}

/// A terminal procedure in the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadedProcedure {
    /// The airport it belongs to.
    pub airport: String,
    /// The database's name for it.
    pub key: String,
    /// What a pilot calls it.
    pub title: String,
    /// What it is.
    pub kind: ProcedureKind,
    /// The guidance of an approach.
    pub guidance: ApproachGuidance,
    /// The transition; none is vectors to final.
    pub transition: Option<String>,
    /// The runway it serves.
    pub runway: Option<String>,
    /// The destination an approach stands in the place of.
    pub replaced: Option<Box<PlanPoint>>,
}

impl LoadedProcedure {
    pub(super) fn of(airport: &str, head: &ProcedureHead, transition: Option<String>) -> Self {
        Self {
            airport: airport.to_owned(),
            key: head.key.clone(),
            title: head.title.clone(),
            kind: head.kind,
            guidance: head.guidance,
            transition,
            runway: head.runway.clone(),
            replaced: None,
        }
    }
}

/// A flight plan.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FlightPlan {
    /// The pilot's name for it; without one it is called by its ends.
    pub name: Option<String>,
    /// Its points in order.
    pub points: Vec<PlanPoint>,
    /// The procedures in it.
    pub procedures: Vec<LoadedProcedure>,
    /// The fuel flow the pilot planned it with, gallons an hour.
    pub fuel_gph: Option<f64>,
    /// The speed the pilot planned it with, knots.
    pub speed_kt: Option<f64>,
}

impl FlightPlan {
    /// The plan's title: its name, or its first and last points.
    #[must_use]
    pub fn title(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let last = self.destination().or(self.points.last().map(|p| &p.point));
        match (self.points.first(), last) {
            (Some(first), Some(last)) if self.points.len() > 1 => {
                format!("{}-{}", first.point.ident, last.ident)
            }
            (Some(only), _) => only.point.ident.clone(),
            _ => "Empty".to_owned(),
        }
    }

    /// The airport the plan ends at, also while an approach stands in its place.
    #[must_use]
    pub fn destination(&self) -> Option<&NavPoint> {
        let approach = self.procedure(ProcedureKind::Approach);
        let replaced = approach.and_then(|loaded| loaded.replaced.as_deref());
        let airport = |p: &&PlanPoint| p.point.kind == PointKind::Airport;
        replaced
            .or_else(|| self.points.iter().rev().find(airport))
            .map(|p| &p.point)
    }

    /// Length of the whole plan, nautical miles.
    #[must_use]
    pub fn length_nm(&self) -> f64 {
        self.points
            .iter()
            .zip(self.points.iter().skip(1))
            .map(|(a, b)| a.point.at.distance_nm(b.point.at))
            .sum()
    }

    /// The procedure of `kind` in the plan.
    #[must_use]
    pub fn procedure(&self, kind: ProcedureKind) -> Option<&LoadedProcedure> {
        self.procedures.iter().find(|loaded| loaded.kind == kind)
    }

    pub(super) fn insert(&mut self, index: usize, points: Vec<PlanPoint>) {
        let at = index.min(self.points.len());
        self.points.splice(at..at, points);
        // A point that follows itself makes a leg without a course.
        self.points
            .dedup_by(|b, a| a.point.ident == b.point.ident && a.point.at == b.point.at);
    }

    /// Takes a procedure out; the airport an approach stood in for comes back at the end.
    pub(super) fn remove_procedure(&mut self, kind: ProcedureKind) {
        let taken = self.procedures.iter().position(|p| p.kind == kind);
        let taken = taken.map(|index| self.procedures.remove(index));
        self.points
            .retain(|p| p.origin != PointOrigin::Procedure(kind));
        if let Some(airport) = taken.and_then(|loaded| loaded.replaced) {
            self.insert(self.points.len(), alloc::vec![*airport]);
        }
    }

    /// Puts `fixes` where a procedure of its kind belongs: a departure after the airport it
    /// leaves, an arrival before the airport or the approach it leads to, and an approach at
    /// the end, in the place of the airport the plan ends at.
    pub(super) fn load(&mut self, mut loaded: LoadedProcedure, fixes: Vec<ProcedureFix>) {
        let kind = loaded.kind;
        self.remove_procedure(kind);
        let points: Vec<PlanPoint> = fixes
            .into_iter()
            .map(|fix| PlanPoint {
                point: fix.point,
                limit: fix.limit,
                role: fix.role,
                origin: PointOrigin::Procedure(kind),
            })
            .collect();
        let at = match kind {
            ProcedureKind::Departure => self
                .points
                .iter()
                .position(|p| p.point.ident == loaded.airport)
                .map_or(0, |index| index + 1),
            ProcedureKind::Arrival => {
                let approach = PointOrigin::Procedure(ProcedureKind::Approach);
                let begins = self.points.iter().position(|p| p.origin == approach);
                let served = |p: &PlanPoint| p.point.ident == loaded.airport;
                begins
                    .or_else(|| self.points.iter().rposition(served))
                    .unwrap_or(self.points.len())
            }
            ProcedureKind::Approach => {
                let ends = |p: &PlanPoint| p.point.kind == PointKind::Airport;
                if self.points.last().is_some_and(ends) {
                    loaded.replaced = self.points.pop().map(Box::new);
                }
                self.points.len()
            }
        };
        self.insert(at, points);
        self.procedures.push(loaded);
    }

    /// The plan flown the other way, without its procedures.
    #[must_use]
    pub fn inverted(&self) -> Self {
        let mut points: Vec<PlanPoint> = self
            .points
            .iter()
            .filter(|p| !matches!(p.origin, PointOrigin::Procedure(_)))
            .cloned()
            .collect();
        points.reverse();
        for point in &mut points {
            point.limit = None;
        }
        Self {
            points,
            procedures: Vec::new(),
            ..self.clone()
        }
    }
}
