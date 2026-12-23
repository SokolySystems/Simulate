//! Departures, arrivals and approaches, from the compiled FAA procedure pack.

mod levels;
mod steps;
#[cfg(test)]
mod tests;
mod title;

use flightdeck_map::cifp::{
    CifpDatabase, CifpLegSummary, CifpProcedureSummary, CifpTransitionSummary,
};
use sim3x_avionics::navdata::{ApproachGuidance, ProcedureHead, ProcedureKind};

pub(crate) use levels::ServiceLevels;
pub(crate) use steps::Step;

/// The pack's codes for what a stretch of a procedure is.
const RUNWAY_PHASE: u8 = 0;
const COMMON_PHASE: u8 = 1;
const ENROUTE_PHASE: u8 = 2;

/// The procedures of a pack.
#[derive(Debug, Clone)]
pub(crate) struct Procedures {
    pack: CifpDatabase,
    levels: Option<ServiceLevels>,
}

/// A procedure as the avionics load it.
///
/// A departure or an arrival has two ends to choose, and the avionics choose one, so each
/// different path at the runway end is a procedure of its own.
struct Variant<'a> {
    key: String,
    /// The runway transitions that fly this path.
    runways: Vec<&'a CifpTransitionSummary>,
}

impl Procedures {
    /// The procedures of `pack`, with the service levels of its approaches if known.
    pub(crate) const fn new(pack: CifpDatabase, levels: Option<ServiceLevels>) -> Self {
        Self { pack, levels }
    }

    /// The procedures of the airport `ident`: departures, arrivals, then approaches, each
    /// by title.
    pub(crate) fn heads(&self, ident: &str) -> Vec<ProcedureHead> {
        let summaries = self.of_airport(ident);
        let mut heads: Vec<ProcedureHead> = summaries
            .iter()
            .flat_map(|summary| {
                let variants = self.variants(summary);
                let split = variants.len() > 1;
                variants
                    .into_iter()
                    .filter(|variant| self.has_fixes(summary, variant))
                    .map(move |variant| self.head(summary, variant, split))
            })
            .collect();
        heads.sort_by(|a, b| (a.kind as u8, &a.title).cmp(&(b.kind as u8, &b.title)));
        heads
    }

    /// Whether the airport `ident` has an instrument approach.
    pub(crate) fn has_approach(&self, ident: &str) -> bool {
        let mut summaries = self.of_airport(ident).into_iter();
        summaries.any(|summary| kind(&summary) == ProcedureKind::Approach)
    }

    /// The steps of the procedure `key` of the airport `ident` from `transition`; none if
    /// there is no such procedure or transition.
    pub(crate) fn steps(&self, ident: &str, key: &str, transition: Option<&str>) -> Vec<Step> {
        let summaries = self.of_airport(ident);
        let found = summaries.iter().find_map(|summary| {
            let variant = self.variants(summary).into_iter().find(|v| v.key == key)?;
            Some((summary, variant))
        });
        let Some((summary, variant)) = found else {
            return Vec::new();
        };
        let chosen = match transition {
            None => Vec::new(),
            Some(name) => match enroute(summary).find(|branch| branch.ident == name) {
                Some(branch) => self.legs(branch),
                None => return Vec::new(),
            },
        };
        let common: Vec<_> = summary
            .transitions
            .iter()
            .filter(|branch| branch.phase == COMMON_PHASE)
            .flat_map(|branch| self.legs(branch))
            .collect();
        let runway = variant.runways.first().map(|branch| self.legs(branch));
        let runway = runway.unwrap_or_default();
        match kind(summary) {
            ProcedureKind::Approach => steps::approach(&common, &chosen),
            ProcedureKind::Departure => steps::route([&runway, &common, &chosen]),
            ProcedureKind::Arrival => steps::route([&chosen, &common, &runway]),
        }
    }

    /// What the pack has for an airport. The published data has an approach with ways in but
    /// no final segment, which leads to no runway and is left out.
    fn of_airport(&self, ident: &str) -> Vec<CifpProcedureSummary> {
        let mut summaries = self.pack.procedures_for_airport(ident, None);
        summaries.retain(|summary| {
            let mut branches = summary.transitions.iter();
            kind(summary) != ProcedureKind::Approach || branches.any(|b| b.phase == COMMON_PHASE)
        });
        summaries
    }

    /// Whether any way through a procedure comes to a fix. A departure can be headings and
    /// radar vectors from end to end, which leaves a flight plan nothing to load.
    fn has_fixes(&self, summary: &CifpProcedureSummary, variant: &Variant<'_>) -> bool {
        let own = variant.runways.first().copied().into_iter();
        let shared = summary.transitions.iter();
        own.chain(shared.filter(|branch| branch.phase != RUNWAY_PHASE))
            .any(|branch| self.legs(branch).iter().any(|leg| leg.has_coordinates))
    }

    fn legs(&self, branch: &CifpTransitionSummary) -> Vec<CifpLegSummary> {
        self.pack
            .legs_for_transition(branch.first_leg_index, branch.leg_count)
    }

    fn variants<'a>(&self, summary: &'a CifpProcedureSummary) -> Vec<Variant<'a>> {
        let mut paths: Vec<(Vec<String>, Vec<&CifpTransitionSummary>)> = Vec::new();
        let of_runway = summary
            .transitions
            .iter()
            .filter(|branch| branch.phase == RUNWAY_PHASE);
        for branch in of_runway {
            let path: Vec<String> = self
                .legs(branch)
                .into_iter()
                .filter(|leg| leg.has_coordinates)
                .map(|leg| leg.fix_ident)
                .collect();
            match paths.iter_mut().find(|(known, _)| *known == path) {
                Some((_, runways)) => runways.push(branch),
                None => paths.push((path, vec![branch])),
            }
        }
        let ident = &summary.procedure_ident;
        if paths.len() < 2 {
            return vec![Variant {
                key: ident.clone(),
                runways: paths.pop().map(|(_, runways)| runways).unwrap_or_default(),
            }];
        }
        paths
            .into_iter()
            .map(|(_, runways)| Variant {
                key: match runways.first() {
                    Some(first) => format!("{ident}.{}", first.ident),
                    None => ident.clone(),
                },
                runways,
            })
            .collect()
    }

    fn head(
        &self,
        summary: &CifpProcedureSummary,
        variant: Variant<'_>,
        split: bool,
    ) -> ProcedureHead {
        let kind = kind(summary);
        let ident = &summary.procedure_ident;
        let transitions = enroute(summary)
            .map(|branch| branch.ident.clone())
            .collect();
        if kind == ProcedureKind::Approach {
            let name = title::approach(ident, summary.route_type);
            let guidance = self
                .levels
                .as_ref()
                .and_then(|levels| levels.of(&summary.airport_ident, ident))
                .unwrap_or(name.guidance);
            return ProcedureHead {
                key: variant.key,
                title: name.title,
                kind,
                runway: name.runway,
                guidance,
                transitions,
            };
        }
        let served: Vec<(&str, bool)> = variant
            .runways
            .iter()
            .map(|branch| branch.ident.trim_start_matches("RW"))
            .map(|runway| (runway.trim_end_matches('B'), runway.ends_with('B')))
            .collect();
        let names: Vec<&str> = served.iter().map(|(name, _)| *name).collect();
        ProcedureHead {
            key: variant.key,
            title: if split {
                format!("{ident} RW {}", names.join(", "))
            } else {
                ident.clone()
            },
            kind,
            // `09B` stands for both runways 09, so it names no one of them.
            runway: match served.as_slice() {
                [(one, false)] => Some((*one).to_owned()),
                _ => None,
            },
            guidance: ApproachGuidance::Lnav,
            transitions,
        }
    }
}

fn kind(summary: &CifpProcedureSummary) -> ProcedureKind {
    match summary.kind {
        0 => ProcedureKind::Departure,
        1 => ProcedureKind::Arrival,
        _ => ProcedureKind::Approach,
    }
}

fn enroute(summary: &CifpProcedureSummary) -> impl Iterator<Item = &CifpTransitionSummary> {
    summary
        .transitions
        .iter()
        .filter(|branch| branch.phase == ENROUTE_PHASE)
}
