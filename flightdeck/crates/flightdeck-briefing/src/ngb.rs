//! Top-level Leidos `ngbweatherBriefing` parser, unclassified fallback, and English digest.

pub mod geometry;
pub mod notam;
pub mod weather;

use crate::models::{
    BriefingAttentionItem, BriefingDigest, BriefingHazardCategory, BriefingSeverity,
    NgbParseContext,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub use geometry::parse_hundreds;
pub use notam::{is_procedure_notam, notam_id, notam_severity, same_airport};

/// Extracts prioritized `BriefingAttentionItem`s from a Leidos `ngbweatherBriefing` JSON value.
#[must_use]
pub fn parse_attention_items(ngb: &Value, context: &NgbParseContext) -> Vec<BriefingAttentionItem> {
    let Some(map) = ngb.as_object() else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut append_unique = |item: BriefingAttentionItem| {
        if seen_ids.insert(item.id.clone()) {
            items.push(item);
        }
    };

    weather::parse_tfrs(map.get("tfr"), &mut append_unique);
    let merged_notams = notam::merge_uoas(
        notam::parse_uoas(map.get("uoa")),
        notam::parse_notams(map, context),
    );
    for item in merged_notams {
        append_unique(item);
    }
    weather::parse_weather_advisories(map, &mut append_unique);
    weather::parse_pireps(map.get("uua"), true, &mut append_unique);
    weather::parse_pireps(map.get("pirep"), false, &mut append_unique);
    weather::parse_metars(map.get("metar"), &mut append_unique);
    weather::parse_tafs(map.get("taf"), &mut append_unique);
    for item in unclassified_sections(map) {
        append_unique(item);
    }

    items.sort_by(|lhs, rhs| {
        lhs.severity
            .cmp(&rhs.severity)
            .then_with(|| lhs.title.cmp(&rhs.title))
    });
    items
}

fn is_known_top_level_key(key: &str) -> bool {
    matches!(
        key,
        "tfr"
            | "ddntm"
            | "wst"
            | "ws"
            | "uua"
            | "sevwx"
            | "volcanicAshAdvisory"
            | "nhcbulletin"
            | "cwa"
            | "flowControl"
            | "uoa"
            | "gicing"
            | "gifr"
            | "gllws"
            | "gmtnobscn"
            | "gturbhigh"
            | "gturblo"
            | "gwindsgt30"
            | "icing"
            | "ifr"
            | "llws"
            | "mtnobscn"
            | "turbohigh"
            | "turbolo"
            | "windsgt30"
            | "pirep"
            | "metar"
            | "taf"
            | "areaForecast"
            | "convectiveOutlook"
            | "synopsis"
            | "synopsisSurfaceAnalysis"
            | "fb"
            | "fzlvl"
            | "gfzlvl"
            | "other"
            | "notices"
            | "briefingIdentifier"
            | "fixList"
            | "gfaLinks"
            | "radarSummaryLinks"
    )
}

fn unclassified_sections(ngb: &serde_json::Map<String, Value>) -> Vec<BriefingAttentionItem> {
    let mut keys: Vec<&String> = ngb
        .keys()
        .filter(|k| !k.starts_with("ntm") && !is_known_top_level_key(k))
        .collect();
    keys.sort();
    keys.into_iter()
        .filter_map(|key| {
            let value = ngb.get(key)?;
            if !has_content(value) {
                return None;
            }
            Some(BriefingAttentionItem {
                id: format!("unclassified-{key}"),
                category: BriefingHazardCategory::Unclassified,
                severity: BriefingSeverity::Caution,
                code: key.clone(),
                title: format!("Unclassified section: {key}"),
                summary: "Leidos returned a briefing section this app does not recognise. Check the official PDF.".to_owned(),
                encoded_text: String::new(),
                plain_text: String::new(),
                flight_category: None,
                latitude_deg: None,
                longitude_deg: None,
                geometry: None,
                altitude_label: None,
                notam_keyword: None,
                sections: vec![key.clone()],
                altitude: None,
                passing: None,
                effective: None,
            })
        })
        .collect()
}

fn has_content(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            if let Some(empty) = map.get("isEmpty").and_then(Value::as_bool) {
                return !empty;
            }
            map.values().any(has_content)
        }
        Value::Array(arr) => !arr.is_empty(),
        Value::String(s) => !s.is_empty(),
        Value::Number(_) | Value::Bool(_) => true,
        Value::Null => false,
    }
}

/// Produces a deterministic English aviation digest for a parsed item list, route/area title, and tail number.
#[must_use]
pub fn summarize_deterministic_for_flight(
    items: &[BriefingAttentionItem],
    title: &str,
    tail_number: &str,
) -> BriefingDigest {
    let metrics = collect_digest_metrics(items);
    let headline = build_flight_headline(title, &metrics);
    let spoken = build_flight_spoken_summary(title, tail_number, &metrics);
    let mut ctx = vec![spoken.clone()];
    ctx.extend(metrics.top_summaries.iter().cloned());
    BriefingDigest {
        headline,
        spoken_summary: spoken,
        tfr_count: metrics.tfr_count,
        closed_unsafe_notam_count: metrics.closed_unsafe_count,
        weather_hazard_count: metrics.wx_count,
        notam_count: metrics.notam_count,
        station_categories: metrics.stations,
        top_attention_summaries: metrics.top_summaries,
        ai_prompt_context: ctx.join("\n- "),
    }
}

/// Produces a deterministic English aviation digest for a parsed item list.
#[must_use]
pub fn summarize_deterministic(items: &[BriefingAttentionItem], title: &str) -> BriefingDigest {
    let metrics = collect_digest_metrics(items);
    let headline = build_headline(
        title,
        metrics.tfr_count,
        metrics.closed_unsafe_count,
        metrics.wx_count,
        metrics.notam_count,
    );
    let spoken = build_spoken_summary(
        items,
        title,
        metrics.tfr_count,
        metrics.closed_unsafe_count,
        metrics.wx_count,
        &metrics.stations,
    );
    let top_warning_caution: Vec<String> = items
        .iter()
        .filter(|i| {
            matches!(
                i.severity,
                BriefingSeverity::Warning | BriefingSeverity::Caution
            )
        })
        .take(5)
        .map(|i| format!("{}: {}", i.title, i.summary))
        .collect();
    let mut context_lines = top_warning_caution.clone();
    for (st, cat) in &metrics.stations {
        context_lines.push(format!("{st} METAR {cat}"));
    }

    BriefingDigest {
        headline,
        spoken_summary: spoken,
        tfr_count: metrics.tfr_count,
        closed_unsafe_notam_count: metrics.closed_unsafe_count,
        weather_hazard_count: metrics.wx_count,
        notam_count: metrics.notam_count,
        station_categories: metrics.stations,
        top_attention_summaries: top_warning_caution,
        ai_prompt_context: context_lines.join("\n"),
    }
}

struct DigestMetrics {
    tfr_count: usize,
    closed_unsafe_count: usize,
    wx_count: usize,
    notam_count: usize,
    stations: BTreeMap<String, String>,
    top_summaries: Vec<String>,
}

fn collect_digest_metrics(items: &[BriefingAttentionItem]) -> DigestMetrics {
    let tfr_count = items
        .iter()
        .filter(|i| i.category == BriefingHazardCategory::Tfr)
        .count();
    let closed_unsafe_count = items
        .iter()
        .filter(|i| i.category == BriefingHazardCategory::ClosedUnsafeNotam)
        .count();
    let wx_count = items
        .iter()
        .filter(|i| {
            matches!(
                i.category,
                BriefingHazardCategory::WeatherAdvisory | BriefingHazardCategory::Pirep
            )
        })
        .count();
    let notam_count = items
        .iter()
        .filter(|i| {
            i.category == BriefingHazardCategory::Notam && i.severity != BriefingSeverity::Info
        })
        .count();
    let mut stations = BTreeMap::new();
    for item in items {
        if item.category == BriefingHazardCategory::Metar
            && let Some(cat) = &item.flight_category
            && !cat.is_empty()
            && !item.code.is_empty()
        {
            stations.insert(item.code.clone(), cat.clone());
        }
    }
    let mut alerts: Vec<&BriefingAttentionItem> = items
        .iter()
        .filter(|i| {
            !matches!(
                i.category,
                BriefingHazardCategory::Metar | BriefingHazardCategory::Taf
            )
        })
        .collect();
    alerts.sort_by(|a, b| a.severity.cmp(&b.severity).then(a.title.cmp(&b.title)));
    let top_summaries = alerts
        .into_iter()
        .take(5)
        .map(|i| format!("{}: {}", i.title, i.summary))
        .collect();
    DigestMetrics {
        tfr_count,
        closed_unsafe_count,
        wx_count,
        notam_count,
        stations,
        top_summaries,
    }
}

fn build_flight_headline(title: &str, m: &DigestMetrics) -> String {
    let mut parts = Vec::new();
    if m.tfr_count > 0 {
        parts.push(format!("{} TFR", m.tfr_count));
    }
    if m.closed_unsafe_count > 0 {
        parts.push(format!("{} Closed/Unsafe", m.closed_unsafe_count));
    }
    if m.wx_count > 0 {
        parts.push(format!("{} WX Adv", m.wx_count));
    }
    if m.notam_count > 0 {
        parts.push(format!("{} NOTAM", m.notam_count));
    }
    let cats: Vec<String> = m
        .stations
        .iter()
        .take(3)
        .map(|(k, v)| format!("{k} {v}"))
        .collect();
    if !cats.is_empty() {
        parts.push(cats.join(", "));
    }
    if parts.is_empty() {
        format!("Briefing ready for {title}")
    } else {
        parts.join(" \u{00b7} ")
    }
}

fn build_flight_spoken_summary(title: &str, tail_number: &str, m: &DigestMetrics) -> String {
    let metar_pairs: Vec<String> = m
        .stations
        .iter()
        .take(3)
        .map(|(k, v)| format!("{k} is {v}"))
        .collect();
    let metar_phrase = if metar_pairs.is_empty() {
        String::new()
    } else {
        format!("{}. ", metar_pairs.join(", "))
    };
    format!(
        "Briefing for {title}, aircraft {tail_number}. {metar_phrase}{} TFRs, {} closed or unsafe NOTAMs, {} weather advisories, and {} general NOTAMs.",
        m.tfr_count, m.closed_unsafe_count, m.wx_count, m.notam_count
    )
}

fn build_headline(
    title: &str,
    tfr_count: usize,
    closed_unsafe_count: usize,
    wx_count: usize,
    notam_count: usize,
) -> String {
    let mut parts = Vec::new();
    if tfr_count > 0 {
        parts.push(format!(
            "{tfr_count} active TFR{}",
            if tfr_count == 1 { "" } else { "s" }
        ));
    }
    if closed_unsafe_count > 0 {
        parts.push(format!("{closed_unsafe_count} closed/unsafe NOTAM(s)"));
    }
    if wx_count > 0 {
        parts.push(format!("{wx_count} weather advisory/PIREP(s)"));
    }
    if notam_count > 0 {
        parts.push(format!("{notam_count} notable NOTAM(s)"));
    }
    if parts.is_empty() {
        format!("{title}: Clear \u{2014} no active TFRs or hazardous advisories")
    } else {
        format!("{title}: {}", parts.join(" \u{00b7} "))
    }
}

fn build_spoken_summary(
    items: &[BriefingAttentionItem],
    title: &str,
    tfr_count: usize,
    closed_unsafe_count: usize,
    wx_count: usize,
    stations: &BTreeMap<String, String>,
) -> String {
    let mut sentences = Vec::new();
    if tfr_count > 0 {
        sentences.push(format!(
            "Briefing for {title}. Caution: {tfr_count} active temporary flight restriction{}.",
            if tfr_count == 1 { "" } else { "s" }
        ));
    } else {
        sentences.push(format!(
            "Briefing for {title}. No active temporary flight restrictions along the briefed path."
        ));
    }
    if closed_unsafe_count > 0 {
        sentences.push(format!(
            "{closed_unsafe_count} closed or unsafe NOTAM{} reported in DDNTM.",
            if closed_unsafe_count == 1 { "" } else { "s" }
        ));
    }
    if wx_count > 0 {
        sentences.push(format!(
            "{wx_count} weather advisory or pilot report items."
        ));
    }
    if let Some((first_st, first_cat)) = stations.iter().next() {
        sentences.push(format!("Surface weather at {first_st} is {first_cat}."));
    }
    if let Some(top) = items.first()
        && matches!(
            top.severity,
            BriefingSeverity::Warning | BriefingSeverity::Caution
        )
    {
        sentences.push(format!("Top item: {}, {}.", top.title, top.summary));
    }
    sentences.join(" ")
}
