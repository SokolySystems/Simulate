//! The published service level of satellite approaches.
//!
//! The compiled pack leaves it out. The text file the pack is compiled from has it, on a
//! continuation record of the final approach fix: up to three levels, each with a letter
//! that says whether the approach is authorized for it.

use std::collections::HashMap;

use sim3x_avionics::navdata::ApproachGuidance;

use crate::error::NavDataError;

/// Service levels by airport and approach identifier.
#[derive(Debug, Clone, Default)]
pub(crate) struct ServiceLevels {
    levels: HashMap<(String, String), ApproachGuidance>,
    cycle: String,
}

impl ServiceLevels {
    /// Reads the levels out of an ARINC 424 text file.
    pub(crate) fn read(text: &[u8]) -> Result<Self, NavDataError> {
        let lines = || text.split(|byte| *byte == b'\n');
        let mut levels: HashMap<(String, String), ApproachGuidance> = HashMap::new();
        for line in lines() {
            let Some((airport, approach, guidance)) = level(line) else {
                continue;
            };
            let known = levels
                .entry((airport.to_owned(), approach.to_owned()))
                .or_insert(ApproachGuidance::Lnav);
            if rank(guidance) > rank(*known) {
                *known = guidance;
            }
        }
        if levels.is_empty() {
            return Err(NavDataError::ServiceLevels {
                lines: lines().count(),
            });
        }
        let header = lines().next().unwrap_or_default();
        Ok(Self {
            levels,
            cycle: columns(header, 35, 39).unwrap_or_default().to_owned(),
        })
    }

    /// These levels, if they are of the cycle `procedures`.
    pub(crate) fn of_cycle(self, procedures: &str) -> Result<Self, NavDataError> {
        if self.cycle == procedures {
            return Ok(self);
        }
        Err(NavDataError::ServiceLevelCycle {
            levels: self.cycle,
            procedures: procedures.to_owned(),
        })
    }

    /// The best level of the approach `ident` of `airport`, where the file has one.
    pub(crate) fn of(&self, airport: &str, ident: &str) -> Option<ApproachGuidance> {
        let key = (airport.to_owned(), ident.to_owned());
        self.levels.get(&key).copied()
    }
}

/// The airport, the approach and the guidance a line tells of.
fn level(line: &[u8]) -> Option<(&str, &str, ApproachGuidance)> {
    let is_approach = columns(line, 4, 5)? == "P" && columns(line, 12, 13)? == "F";
    // Of the satellite approaches only `R` ones differ in their level.
    if !is_approach || columns(line, 13, 14)? != "R" {
        return None;
    }
    let guidance = if columns(line, 38, 40)? == "2W" {
        published(line)?
    } else if columns(line, 42, 43)? == "M" && !columns(line, 102, 106)?.is_empty() {
        // A descent angle at the missed approach point is an advisory glidepath.
        ApproachGuidance::LnavPlusV
    } else {
        return None;
    };
    Some((columns(line, 6, 10)?, columns(line, 13, 19)?, guidance))
}

/// The best level a level record authorizes.
fn published(line: &[u8]) -> Option<ApproachGuidance> {
    [40, 51, 62]
        .into_iter()
        .filter(|at| columns(line, *at, at + 1) == Some("A"))
        .filter_map(|at| columns(line, at + 1, at + 11))
        .map(|name| match name {
            "LPV" => ApproachGuidance::Lpv,
            "LNAV/VNAV" => ApproachGuidance::LnavVnav,
            _ => ApproachGuidance::Lnav,
        })
        .max_by_key(|guidance| rank(*guidance))
}

const fn rank(guidance: ApproachGuidance) -> u8 {
    match guidance {
        ApproachGuidance::Lpv => 3,
        ApproachGuidance::LnavVnav => 2,
        ApproachGuidance::LnavPlusV => 1,
        _ => 0,
    }
}

/// The text between two columns counted from zero, without the blanks around it.
fn columns(line: &[u8], first: usize, end: usize) -> Option<&str> {
    std::str::from_utf8(line.get(first..end)?)
        .ok()
        .map(str::trim)
}
