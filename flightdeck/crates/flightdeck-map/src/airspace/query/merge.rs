//! Vertical sector merging, 14 CFR § 71.9 boundary truncation, and FAA operational notes enrichment.

use std::collections::BTreeMap;

use flightbag_core::{AirspacePolygon, AltitudeDatum, CommFrequencyRole, CommIndex};

use super::super::pmtiles::DecodedAirspaceFeature;
use super::geom::{
    OutlineGeoJsonProps, datum_tag, format_alt_summary_exclusive, polygons_centroid,
    polygons_to_outline_geojson,
};
use super::types::{InspectedAirspaceHit, is_background_class_e, resolve_freqs};

struct BandDraft<'a> {
    band: Vec<&'a DecodedAirspaceFeature>,
    rep: &'a DecodedAirspaceFeature,
    min_lower_ft: i32,
    lower_datum: AltitudeDatum,
    lower_exclusive: bool,
    max_upper_ft: i32,
    upper_datum: AltitudeDatum,
    upper_exclusive: bool,
    overlying_exclusion: Option<String>,
    superseded: bool,
}

type GroupKey = (String, String, String, bool);

/// Groups MVT manifold slabs, enforces 14 CFR § 71.9 overlying boundaries, emits volumetric
/// highlight outlines, and enriches hours/operational remarks from raw FAA NASR fields.
pub(super) fn merge_point_hits(
    features: &[&DecodedAirspaceFeature],
    query_pt: (f64, f64),
    comms: Option<&CommIndex>,
) -> Vec<InspectedAirspaceHit> {
    let mut groups: BTreeMap<GroupKey, Vec<&DecodedAirspaceFeature>> = BTreeMap::new();
    for &feat in features {
        let cls = feat.volume.classification;
        let is_agl_upper = matches!(feat.display_upper_datum, AltitudeDatum::Agl);
        let key = (
            feat.raw_airspace_key.clone(),
            cls.class_code().to_owned(),
            cls.local_type_tag().to_owned(),
            is_agl_upper,
        );
        groups.entry(key).or_default().push(feat);
    }

    let mut drafts = Vec::with_capacity(groups.len());
    for (_, mut group) in groups {
        group.sort_by_key(|f| {
            (
                f.volume.lower.value_ft,
                f.volume.upper.value_ft,
                part_floor_rank(&f.part),
            )
        });
        for slice in partition_vertical_bands(&group) {
            if let Some(draft) = build_band_draft(slice) {
                drafts.push(draft);
            }
        }
    }

    enforce_regulatory_precedence(&mut drafts);
    drafts
        .into_iter()
        .filter(|d| !d.superseded)
        .map(|d| finalize_band(d, query_pt, comms))
        .collect()
}

fn partition_vertical_bands<'a>(
    sorted: &[&'a DecodedAirspaceFeature],
) -> Vec<Vec<&'a DecodedAirspaceFeature>> {
    let mut bands: Vec<Vec<&'a DecodedAirspaceFeature>> = Vec::new();
    let mut cur_band: Vec<&'a DecodedAirspaceFeature> = Vec::new();
    let mut cur_max_upper = i32::MIN;

    for &feat in sorted {
        let lo = feat.volume.lower.value_ft;
        let hi = feat.volume.upper.value_ft.max(lo);
        if cur_band.is_empty() || lo <= cur_max_upper {
            cur_max_upper = cur_max_upper.max(hi);
            cur_band.push(feat);
        } else {
            bands.push(cur_band);
            cur_band = vec![feat];
            cur_max_upper = hi;
        }
    }
    if !cur_band.is_empty() {
        bands.push(cur_band);
    }
    bands
}

fn build_band_draft<'a>(band: Vec<&'a DecodedAirspaceFeature>) -> Option<BandDraft<'a>> {
    let floor_rep = band.iter().copied().min_by_key(|f| {
        (
            f.volume.lower.value_ft,
            part_floor_rank(&f.part),
            f.volume.upper.value_ft,
        )
    })?;
    let roof_rep = band.iter().copied().min_by_key(|f| {
        (
            std::cmp::Reverse(f.volume.upper.value_ft),
            part_roof_rank(&f.part),
            f.volume.lower.value_ft,
        )
    })?;
    let min_lower_ft = floor_rep.volume.lower.value_ft;
    let max_upper_ft = roof_rep.volume.upper.value_ft.max(min_lower_ft);
    Some(BandDraft {
        rep: floor_rep,
        min_lower_ft,
        lower_datum: floor_rep.volume.lower.datum,
        lower_exclusive: floor_rep.volume.lower.exclusive,
        max_upper_ft,
        upper_datum: roof_rep.display_upper_datum,
        upper_exclusive: roof_rep.volume.upper.exclusive,
        overlying_exclusion: None,
        superseded: false,
        band,
    })
}

fn enforce_regulatory_precedence(drafts: &mut [BandDraft<'_>]) {
    let snap: Vec<(String, String, i32, i32, AltitudeDatum, AltitudeDatum)> = drafts
        .iter()
        .map(|d| {
            (
                d.rep.volume.classification.class_code().to_owned(),
                d.rep.volume.name.clone(),
                d.min_lower_ft,
                d.max_upper_ft,
                d.lower_datum,
                d.upper_datum,
            )
        })
        .collect();

    for under in drafts {
        let u_cls = under.rep.volume.classification.class_code();
        if !matches!(u_cls, "C" | "D" | "E") || matches!(under.upper_datum, AltitudeDatum::Agl) {
            continue;
        }
        let best_overlap = snap
            .iter()
            .filter(|(o_cls, _, o_lo, o_hi, _, _)| {
                is_higher_precedence(o_cls, u_cls)
                    && *o_lo < under.max_upper_ft
                    && *o_hi > under.min_lower_ft
            })
            .min_by_key(|(_, _, o_lo, _, _, _)| *o_lo);

        if let Some((_, over_name, o_lo, o_hi, o_lo_d, _)) = best_overlap {
            if *o_lo <= under.min_lower_ft && *o_hi >= under.max_upper_ft {
                under.superseded = true;
            } else if *o_lo > under.min_lower_ft && *o_lo < under.max_upper_ft {
                under.max_upper_ft = *o_lo;
                under.upper_exclusive = true;
                if matches!(*o_lo_d, AltitudeDatum::Msl | AltitudeDatum::FlightLevel) {
                    under.upper_datum = *o_lo_d;
                }
                under.overlying_exclusion = Some(over_name.clone());
            }
            continue;
        }

        if under.upper_exclusive
            && let Some((_, over_name, _, _, _, _)) =
                snap.iter().find(|(o_cls, _, o_lo, _, _, _)| {
                    is_higher_precedence(o_cls, u_cls) && *o_lo == under.max_upper_ft
                })
        {
            under.overlying_exclusion = Some(over_name.clone());
        }
    }
}

fn build_band_outline(
    draft: &BandDraft<'_>,
    class_code: &str,
    query_pt: (f64, f64),
) -> (f64, f64, String) {
    let highlight_polys = select_highlight_polygons(
        &draft.band,
        class_code,
        draft.min_lower_ft,
        draft.max_upper_ft,
    );
    let (clat, clon) = first_centroid(&highlight_polys).unwrap_or(query_pt);
    let outline_geojson = polygons_to_outline_geojson(
        &highlight_polys,
        OutlineGeoJsonProps {
            class_code,
            lower_ft: draft.min_lower_ft,
            upper_ft: draft.max_upper_ft,
            lower_datum: draft.lower_datum,
            upper_datum: draft.upper_datum,
        },
    );
    (clat, clon, outline_geojson)
}

fn finalize_band(
    draft: BandDraft<'_>,
    query_pt: (f64, f64),
    comms: Option<&CommIndex>,
) -> InspectedAirspaceHit {
    let agency = first_non_empty(
        draft
            .band
            .iter()
            .filter_map(|f| f.volume.controlling_agency.as_deref()),
    );
    let mut hours = first_non_empty(
        draft
            .band
            .iter()
            .filter_map(|f| f.volume.hours_of_use.as_deref()),
    );
    let freqs_raw = first_non_empty(draft.band.iter().map(|f| f.freqs_raw.as_str()));
    let mvt_notes = collect_mvt_notes(&draft.band);

    let cls = draft.rep.volume.classification;
    let class_code = cls.class_code();
    let is_blanket = draft
        .band
        .iter()
        .any(|f| f.is_enroute_blanket || is_background_class_e(f.volume.classification));
    let (clat, clon, outline_geojson) = build_band_outline(&draft, class_code, query_pt);
    let freqs = resolve_freqs(
        &freqs_raw,
        &agency,
        &draft.rep.volume.ident,
        query_pt.0,
        query_pt.1,
        draft.min_lower_ft,
        draft.max_upper_ft,
        comms,
    );
    let mut remarks = String::new();
    enrich_operational_notes(
        class_code,
        &draft.rep.volume.ident,
        &mut hours,
        draft.overlying_exclusion.as_deref(),
        &mvt_notes,
        &mut remarks,
        comms,
    );

    InspectedAirspaceHit {
        airspace_key: draft.rep.raw_airspace_key.clone(),
        ident: draft.rep.volume.ident.clone(),
        name: draft.rep.volume.name.clone(),
        class_code: class_code.to_owned(),
        local_type: cls.local_type_tag().to_owned(),
        lower_ft: draft.min_lower_ft,
        upper_ft: draft.max_upper_ft,
        lower_datum: datum_tag(draft.lower_datum).to_owned(),
        upper_datum: datum_tag(draft.upper_datum).to_owned(),
        altitude_summary: format_alt_summary_exclusive(
            draft.min_lower_ft,
            draft.lower_datum,
            draft.lower_exclusive,
            draft.max_upper_ft,
            draft.upper_datum,
            draft.upper_exclusive,
        ),
        agency,
        hours,
        is_enroute_blanket: is_blanket,
        center_lat: clat,
        center_lon: clon,
        frequencies: freqs,
        remarks,
        cruise_table: None,
        outline_geojson,
    }
}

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

fn select_highlight_polygons<'a>(
    band: &[&'a DecodedAirspaceFeature],
    class_code: &str,
    min_lower_ft: i32,
    max_upper_ft: i32,
) -> Vec<&'a AirspacePolygon> {
    let full: Vec<&'a AirspacePolygon> = band
        .iter()
        .filter(|f| f.part == "full")
        .flat_map(|f| f.volume.polygons.iter())
        .collect();
    if !full.is_empty() {
        return full;
    }
    if min_lower_ft > 0 {
        let floor_polys: Vec<&'a AirspacePolygon> = band
            .iter()
            .filter(|f| f.part == "floor" && f.volume.lower.value_ft == min_lower_ft)
            .flat_map(|f| f.volume.polygons.iter())
            .collect();
        if !floor_polys.is_empty() {
            return floor_polys;
        }
    }
    if class_code == "D" {
        let roof_polys: Vec<&'a AirspacePolygon> = band
            .iter()
            .filter(|f| f.part == "roof" && f.volume.upper.value_ft == max_upper_ft)
            .flat_map(|f| f.volume.polygons.iter())
            .collect();
        if !roof_polys.is_empty() {
            return roof_polys;
        }
    }
    let wall_polys: Vec<&'a AirspacePolygon> = band
        .iter()
        .filter(|f| f.part == "walls" && f.volume.lower.value_ft == min_lower_ft)
        .flat_map(|f| f.volume.polygons.iter())
        .collect();
    if !wall_polys.is_empty() {
        return wall_polys;
    }
    band.first()
        .map(|f| f.volume.polygons.iter().collect())
        .unwrap_or_default()
}

fn collect_mvt_notes(band: &[&DecodedAirspaceFeature]) -> Vec<String> {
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

fn is_higher_precedence(over_class: &str, under_class: &str) -> bool {
    match under_class {
        "C" => over_class == "B",
        "D" | "E" => matches!(over_class, "B" | "C"),
        _ => false,
    }
}

fn first_non_empty<'a>(mut iter: impl Iterator<Item = &'a str>) -> String {
    iter.find(|s| !s.is_empty()).unwrap_or("").to_owned()
}

fn first_centroid(polys: &[&AirspacePolygon]) -> Option<(f64, f64)> {
    let poly = (*polys.first()?).clone();
    polygons_centroid(std::slice::from_ref(&poly))
}

fn part_floor_rank(part: &str) -> u8 {
    match part {
        "floor" => 0,
        "full" => 1,
        "walls" => 2,
        "roof" => 3,
        _ => 4,
    }
}

fn part_roof_rank(part: &str) -> u8 {
    match part {
        "roof" => 0,
        "full" => 1,
        "walls" => 2,
        "floor" => 3,
        _ => 4,
    }
}
