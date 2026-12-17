//! Communication and operating notes associated with the selected sector.
use super::super::pmtiles::DecodedAirspaceFeature;
use flightbag_core::{CommFrequencyRole, CommIndex};

/// Enriches airspace `hours` and `remarks` from raw FAA NASR fields (`notes`, `TWR_HRS`, `FRQ.csv`).
pub(super) fn enrich_operational_notes(
    class_code: &str,
    ident: &str,
    hours: &mut String,
    overlying_exclusion: Option<&str>,
    mvt_notes: &[String],
    remarks_out: &mut String,
    comms: Option<&CommIndex>,
) {
    let mut lines: Vec<String> = Vec::new();
    for note in mvt_notes {
        push_unique_line(&mut lines, note);
    }
    if let Some(over_name) = overlying_exclusion {
        push_unique_line(
            &mut lines,
            &format!("Excludes overlying {over_name} (14 CFR § 71.9)."),
        );
    }
    if !ident.is_empty()
        && matches!(class_code, "B" | "C" | "D" | "E")
        && let Some(idx) = comms
    {
        let recs = idx.airport_frequencies(ident);
        if is_notam_hours_stub(hours)
            && let Some(twr_hrs) = recs
                .iter()
                .find(|r| r.role == CommFrequencyRole::Tower && !r.hours.trim().is_empty())
                .map(|r| r.hours.trim())
        {
            *hours = format!("{twr_hrs} (NOTAM)");
        }
        for rec in recs {
            if !is_relevant_comm_role(rec.role) || rec.remark.trim().is_empty() {
                continue;
            }
            for clause in rec.remark.split(';') {
                let cleaned = clause.trim();
                if is_operational_remark_clause(cleaned) {
                    push_unique_line(&mut lines, cleaned);
                }
            }
        }
    }
    *remarks_out = lines.join("\n");
}

pub(super) fn collect_mvt_notes(band: &[&DecodedAirspaceFeature]) -> Vec<String> {
    let mut out = Vec::new();
    for feat in band {
        for line in feat.notes.lines() {
            push_unique_line(&mut out, line.trim());
        }
    }
    out
}

fn push_unique_line(lines: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return;
    }
    let up = trimmed.to_ascii_uppercase();
    if !lines
        .iter()
        .any(|existing| existing.to_ascii_uppercase() == up)
    {
        lines.push(trimmed.to_owned());
    }
}

fn is_notam_hours_stub(hours: &str) -> bool {
    let t = hours.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("NOTAM")
        || t.to_ascii_uppercase().contains("REFERENCES NOTAM")
}

const fn is_relevant_comm_role(role: CommFrequencyRole) -> bool {
    matches!(
        role,
        CommFrequencyRole::Tower
            | CommFrequencyRole::Clearance
            | CommFrequencyRole::Ctaf
            | CommFrequencyRole::Approach
            | CommFrequencyRole::Departure
            | CommFrequencyRole::Ground
            | CommFrequencyRole::Atis
    )
}

fn is_operational_remark_clause(clause: &str) -> bool {
    if clause.is_empty() {
        return false;
    }
    let up = clause.to_ascii_uppercase();
    let is_field_lighting_or_arff = up.starts_with("ACTVT ")
        || up == "DUSK-DAWN"
        || up.starts_with("ARFF ")
        || up.starts_with("FOR ARFF ")
        || up.starts_with("CTAF OR ");
    if is_field_lighting_or_arff {
        return false;
    }
    up.contains("TWR")
        || up.contains("CLSD")
        || up.contains("CTAF")
        || up.contains("CLASS ")
        || up.contains("AIRSPACE")
        || up.contains("RADAR")
        || up.contains("PPR")
        || up.contains("HRS")
        || up.contains("NOT AVBL")
        || up.contains("NOT AVAILABLE")
        || up.contains("WHEN ")
        || up.contains("FOR CD")
}

pub(super) fn first_non_empty<'a>(mut iter: impl Iterator<Item = &'a str>) -> String {
    iter.find(|s| !s.is_empty()).unwrap_or("").to_owned()
}
