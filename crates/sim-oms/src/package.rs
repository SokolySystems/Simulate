//! OMS Mission Package Worksheet (MPW), compliance tiers, and CSRC/CSAS cybersecurity metadata.

use serde::{Deserialize, Serialize};

use crate::state::StatusPeriodSec;

/// OMS Architecture Compliance Tier (§7.5, lowest-tier rollup).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ComplianceTier {
    /// Tier 1: basic status, control, position, tasking, and product metadata.
    Tier1 = 1,
    /// Tier 2: adds settings, capabilities, activities, requirements, and mission/resource plans.
    Tier2 = 2,
    /// Tier 3: adds full enterprise mission autonomy and extended service contracts.
    Tier3 = 3,
}

/// OMS Cyber Security Risk Category (§3.6 / §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Csrc {
    /// Low impact cybersecurity category.
    Low = 1,
    /// Moderate impact cybersecurity category.
    Moderate = 2,
    /// High impact cybersecurity category.
    High = 3,
}

/// Cyber Security Architecture Standard (CSAS) assurance level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Csas {
    /// Baseline CSAS tier.
    Tier1 = 1,
    /// Enhanced CSAS tier.
    Tier2 = 2,
    /// High-assurance CSAS tier.
    Tier3 = 3,
}

/// Element role in an OMS Mission Architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArchitectureElementKind {
    /// Host platform / OMS integration environment.
    Platform,
    /// Physical hardware or virtualized mission subsystem (sensor, RF, weapon, EW).
    Subsystem,
    /// Software mission service communicating over the CAL.
    Service,
    /// Cross-domain or security isolator (assessed per Section 6, excluded from tier rollup).
    Isolator,
}

/// Single row of an OMS Mission Package Worksheet (MPW).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageElement {
    /// Stable element identifier.
    pub id: String,
    /// Human-readable element name.
    pub name: String,
    /// Architectural role.
    pub kind: ArchitectureElementKind,
    /// OMS compliance tier (`None` permitted only for `Isolator`).
    pub tier: Option<ComplianceTier>,
    /// Cyber Security Risk Category.
    pub csrc: Csrc,
    /// Cyber Security Architecture Standard tier.
    pub csas: Csas,
    /// Configured heartbeat status period in seconds (1..=600 when applicable).
    pub status_period_sec: Option<u16>,
}

/// Mission Package Worksheet capturing platform, subsystems, services, and isolators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionPackageWorksheet {
    /// Mission package identifier.
    pub package_id: String,
    /// OMS specification version string (typically `"2.5"`).
    pub oms_version: String,
    /// Registered architecture elements.
    pub elements: Vec<PackageElement>,
}

impl MissionPackageWorksheet {
    /// Creates a new worksheet targeting OMS `oms_version` (e.g. `"2.5"`).
    #[must_use]
    pub fn new(package_id: impl Into<String>, oms_version: impl Into<String>) -> Self {
        Self {
            package_id: package_id.into(),
            oms_version: oms_version.into(),
            elements: Vec::new(),
        }
    }

    /// Computes effective mission package compliance tier per OMS §7.5
    /// (`RQMT STD-009208`, `STD-009210`, `STD-009212`): the lowest tier among
    /// Platform, Subsystem, and Service elements, ignoring Isolators.
    ///
    /// Returns `None` if no tiered element exists or any non-isolator omits a tier.
    #[must_use]
    pub fn effective_tier(&self) -> Option<ComplianceTier> {
        let mut min_tier: Option<ComplianceTier> = None;
        for elem in &self.elements {
            if elem.kind == ArchitectureElementKind::Isolator {
                continue;
            }
            let tier = elem.tier?;
            min_tier = Some(match min_tier {
                Some(cur) => cur.min(tier),
                None => tier,
            });
        }
        min_tier
    }

    /// Returns the highest Cyber Security Risk Category declared across all elements.
    #[must_use]
    pub fn highest_csrc(&self) -> Option<Csrc> {
        self.elements.iter().map(|e| e.csrc).max()
    }

    /// Returns element identifiers whose declared `status_period_sec` violates `1..=600`.
    #[must_use]
    pub fn invalid_status_periods(&self) -> Vec<String> {
        let mut bad = Vec::new();
        for elem in &self.elements {
            if let Some(sec) = elem.status_period_sec
                && StatusPeriodSec::new(sec).is_err()
            {
                bad.push(elem.id.clone());
            }
        }
        bad
    }
}
