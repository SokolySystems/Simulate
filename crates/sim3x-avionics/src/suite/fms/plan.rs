//! The flight plan: its points, where they came from and the procedures in it.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::navdata::{
    AltitudeLimit, ApproachGuidance, FixRole, NavPoint, ProcedureFix, ProcedureHead, ProcedureKind,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl FlightPlan {
    /// The plan's title: its name, or its first and last points.
    #[must_use]
    pub fn title(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        match (self.points.first(), self.points.last()) {
            (Some(first), Some(last)) if self.points.len() > 1 => {
                format!("{} / {}", first.point.ident, last.point.ident)
            }
            (Some(only), _) => only.point.ident.clone(),
            _ => "Empty".to_owned(),
        }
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

    pub(super) fn remove_procedure(&mut self, kind: ProcedureKind) {
        self.procedures.retain(|loaded| loaded.kind != kind);
        self.points
            .retain(|p| p.origin != PointOrigin::Procedure(kind));
    }

    /// Puts `fixes` where a procedure of its kind belongs: a departure after the airport
    /// it leaves, an arrival or approach before or after the airport it serves.
    pub(super) fn load(&mut self, loaded: LoadedProcedure, fixes: Vec<ProcedureFix>) {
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
        let airport = self
            .points
            .iter()
            .rposition(|p| p.point.ident == loaded.airport);
        let at = match kind {
            ProcedureKind::Departure => self
                .points
                .iter()
                .position(|p| p.point.ident == loaded.airport)
                .map_or(0, |index| index + 1),
            ProcedureKind::Arrival => airport.unwrap_or(self.points.len()),
            ProcedureKind::Approach => airport.map_or(self.points.len(), |index| index + 1),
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
            name: self.name.clone(),
            points,
            procedures: Vec::new(),
        }
    }
}
