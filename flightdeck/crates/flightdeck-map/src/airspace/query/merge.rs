//! Vertical sector merging, 14 CFR § 71.9 boundary truncation, and FAA operational notes enrichment.

use std::collections::BTreeMap;

use flightbag_core::{AirspacePolygon, AltitudeDatum, CommIndex, VerticalLimit};

use super::super::pmtiles::{CeilingSource, DecodedAirspaceFeature};
use super::geom::{
    OutlineGeoJsonProps, format_alt_summary_exclusive, polygons_centroid,
    polygons_to_outline_geojson,
};
use super::notes::{collect_mvt_notes, enrich_operational_notes, first_non_empty};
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
    ceiling_source: CeilingSource,
    overlying_exclusion: Option<String>,
    superseded: bool,
}

type GroupKey = (
    String,
    String,
    String,
    String,
    CeilingSource,
    Option<(VerticalLimit, VerticalLimit)>,
);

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
        // Only manifold faces may be recombined. Full volumes can have coincident
        // numeric limits with different reference planes or boundary ownership.
        let limits = (feat.part == "full").then_some((feat.volume.lower, feat.volume.upper));
        let key = (
            feat.raw_airspace_key.clone(),
            feat.volume.name.clone(),
            cls.class_code().to_owned(),
            cls.local_type_tag().to_owned(),
            feat.ceiling_source,
            limits,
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

fn ceiling_order(feat: &DecodedAirspaceFeature) -> i32 {
    if feat.volume.upper.datum == AltitudeDatum::Unlimited {
        i32::MAX
    } else {
        feat.volume.upper.value_ft
    }
}

fn partition_vertical_bands<'a>(
    sorted: &[&'a DecodedAirspaceFeature],
) -> Vec<Vec<&'a DecodedAirspaceFeature>> {
    let mut bands: Vec<Vec<&'a DecodedAirspaceFeature>> = Vec::new();
    let mut cur_band: Vec<&'a DecodedAirspaceFeature> = Vec::new();
    let mut cur_max_upper = i32::MIN;

    for &feat in sorted {
        let lo = feat.volume.lower.value_ft;
        let hi = ceiling_order(feat);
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
            std::cmp::Reverse(ceiling_order(f)),
            part_roof_rank(&f.part),
            f.volume.lower.value_ft,
        )
    })?;
    let min_lower_ft = floor_rep.volume.lower.value_ft;
    let upper = if band
        .iter()
        .any(|f| matches!(f.part.as_str(), "roof" | "full"))
    {
        roof_rep.volume.upper
    } else {
        floor_rep.sector_ceiling()
    };
    let max_upper_ft = upper.value_ft;
    Some(BandDraft {
        rep: floor_rep,
        min_lower_ft,
        lower_datum: floor_rep.volume.lower.datum,
        lower_exclusive: floor_rep.volume.lower.exclusive,
        max_upper_ft,
        upper_datum: upper.datum,
        upper_exclusive: upper.exclusive,
        ceiling_source: floor_rep.ceiling_source,
        overlying_exclusion: None,
        superseded: false,
        band,
    })
}

fn enforce_regulatory_precedence(drafts: &mut [BandDraft<'_>]) {
    // AGL and pressure levels cannot establish overlap with an MSL shelf.
    let comparable = |d: &BandDraft<'_>| {
        matches!(d.lower_datum, AltitudeDatum::Msl | AltitudeDatum::Surface)
            && d.upper_datum == AltitudeDatum::Msl
            && d.ceiling_source == CeilingSource::Defined
    };
    let snap: Vec<_> = drafts
        .iter()
        .filter(|d| comparable(d))
        .map(|d| {
            (
                d.rep.volume.classification.class_code(),
                d.rep.volume.name.clone(),
                d.min_lower_ft,
                d.max_upper_ft,
                d.lower_exclusive,
            )
        })
        .collect();
    for under in drafts {
        let u_cls = under.rep.volume.classification.class_code();
        if !matches!(u_cls, "C" | "D" | "E") || !comparable(under) {
            continue;
        }
        let best_overlap = snap
            .iter()
            .filter(|(cls, _, lo, hi, _)| {
                is_higher_precedence(cls, u_cls)
                    && *lo < under.max_upper_ft
                    && *hi > under.min_lower_ft
            })
            .min_by_key(|(_, _, lo, _, _)| *lo);
        if let Some((_, name, lo, hi, exclusive)) = best_overlap {
            if *lo <= under.min_lower_ft && *hi >= under.max_upper_ft {
                under.superseded = true;
            } else if *lo > under.min_lower_ft {
                under.max_upper_ft = *lo;
                under.upper_exclusive = !exclusive;
                under.overlying_exclusion = Some(name.clone());
            }
            continue;
        }
        if under.upper_exclusive
            && let Some((_, name, _, _, _)) = snap.iter().find(|(cls, _, lo, _, _)| {
                is_higher_precedence(cls, u_cls) && *lo == under.max_upper_ft
            })
        {
            under.overlying_exclusion = Some(name.clone());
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
            ceiling_source: draft.ceiling_source,
            transition: draft.rep.transition_ceiling(),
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
        lower_datum: draft.lower_datum.tag().to_owned(),
        upper_datum: draft.ceiling_source.tag(draft.upper_datum).to_owned(),
        altitude_summary: format_alt_summary_exclusive(
            draft.min_lower_ft,
            draft.lower_datum,
            draft.lower_exclusive,
            draft.max_upper_ft,
            draft.upper_datum,
            draft.upper_exclusive,
            draft.ceiling_source,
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

fn is_higher_precedence(over_class: &str, under_class: &str) -> bool {
    match under_class {
        "C" => over_class == "B",
        "D" | "E" => matches!(over_class, "B" | "C"),
        _ => false,
    }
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
