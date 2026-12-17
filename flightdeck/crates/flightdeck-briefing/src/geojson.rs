//! RFC 7946 GeoJSON builder for `BriefingAttentionItem`s (`design-briefing-map §5.2`, `§6.2`).

mod point_layers;

use crate::models::{
    BriefingAirportBadge, BriefingAltitudeDatum, BriefingAltitudeReference, BriefingAttentionItem,
    BriefingFilterGroup, BriefingHazardCategory, BriefingItemFilter, BriefingRunwayClosureLine,
    BriefingSeverity,
};
use point_layers::{
    append_diamond_features, append_runway_closure_features, group_name, is_single_point,
    item_lat_lon, mark_selected, point_feature, sort_rank,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// SVS 3D airspace volume parameters returned by [`volume_for_item`].
#[derive(Clone, Debug, PartialEq)]
pub struct BriefingVolume {
    /// Floor in metres.
    pub base_m: f64,
    /// Finite ceiling in metres, absent only for an explicitly unlimited volume.
    pub top_m: Option<f64>,
    /// Vertical datum (`"agl"` or `"msl"`).
    pub datum: &'static str,
    /// Floor reference for per-vertex placement.
    pub lower_reference: BriefingAltitudeReference,
    /// Ceiling reference, retaining the difference between UNL, FL, and MSL.
    pub upper_reference: BriefingAltitudeReference,
}

/// Builds an RFC 7946 `FeatureCollection` JSON string matching MapLibre & SVS overlay schemas.
#[must_use]
pub fn build_geojson(
    items: &[BriefingAttentionItem],
    visible_groups: &HashSet<BriefingFilterGroup>,
    item_filters: &HashSet<BriefingItemFilter>,
    selected_item_ids: &HashSet<String>,
    runway_closures: &[BriefingRunwayClosureLine],
    anchored_coords: Option<&HashMap<String, (f64, f64)>>,
) -> String {
    build_geojson_with_sub(
        items,
        visible_groups,
        item_filters,
        selected_item_ids,
        None,
        runway_closures,
        anchored_coords,
    )
}

/// Builds RFC 7946 GeoJSON supporting both `selected_item_ids` and an in-cluster `sub_selected_item_id`.
#[must_use]
pub fn build_geojson_with_sub(
    items: &[BriefingAttentionItem],
    visible_groups: &HashSet<BriefingFilterGroup>,
    item_filters: &HashSet<BriefingItemFilter>,
    selected_item_ids: &HashSet<String>,
    sub_selected_item_id: Option<&str>,
    runway_closures: &[BriefingRunwayClosureLine],
    anchored_coords: Option<&HashMap<String, (f64, f64)>>,
) -> String {
    let visible: Vec<&BriefingAttentionItem> = items
        .iter()
        .filter(|item| {
            visible_groups.contains(&item.category.filter_group())
                && item_filters.contains(&item.item_filter())
                && item.severity != BriefingSeverity::Info
        })
        .collect();
    let selected_airports = collect_selected_airports(items, selected_item_ids);

    let mut features = Vec::with_capacity(visible.len());
    append_area_features(
        &visible,
        selected_item_ids,
        sub_selected_item_id,
        &mut features,
    );
    append_badge_features(&visible, &selected_airports, anchored_coords, &mut features);
    append_metar_features(
        &visible,
        selected_item_ids,
        sub_selected_item_id,
        anchored_coords,
        &mut features,
    );
    append_passing_features(
        &visible,
        selected_item_ids,
        sub_selected_item_id,
        &mut features,
    );
    append_runway_closure_features(
        &visible,
        runway_closures,
        selected_item_ids,
        sub_selected_item_id,
        &mut features,
    );
    append_diamond_features(
        &visible,
        selected_item_ids,
        sub_selected_item_id,
        anchored_coords,
        &mut features,
    );

    serde_json::to_string(&json!({
        "type": "FeatureCollection",
        "features": features,
    }))
    .unwrap_or_else(|_| String::from("{\"type\":\"FeatureCollection\",\"features\":[]}"))
}

fn collect_selected_airports(
    items: &[BriefingAttentionItem],
    selected_item_ids: &HashSet<String>,
) -> HashSet<String> {
    items
        .iter()
        .filter(|i| selected_item_ids.contains(&i.id))
        .filter_map(|item| match item.category {
            BriefingHazardCategory::Notam
            | BriefingHazardCategory::ClosedUnsafeNotam
            | BriefingHazardCategory::Unclassified => {
                let has_own_shape = is_single_point(item)
                    || item
                        .geometry
                        .as_ref()
                        .and_then(|g| g.closed_polygon_ring_lon_lat(36))
                        .is_some();
                (!has_own_shape).then(|| airport_key(&item.code))
            }
            _ => None,
        })
        .collect()
}

fn append_area_features(
    visible: &[&BriefingAttentionItem],
    selected_ids: &HashSet<String>,
    sub_selected_id: Option<&str>,
    out: &mut Vec<Value>,
) {
    for &item in visible {
        let Some(ring) = item
            .geometry
            .as_ref()
            .and_then(|g| g.closed_polygon_ring_lon_lat(36))
        else {
            continue;
        };
        let mut props = Map::new();
        props.insert("item_id".to_owned(), Value::String(item.id.clone()));
        props.insert(
            "kind".to_owned(),
            Value::String(format!("{}_area", group_name(item.category))),
        );
        props.insert(
            "hazard_group".to_owned(),
            Value::String(group_name(item.category).to_owned()),
        );
        props.insert(
            "severity".to_owned(),
            Value::String(item.severity.as_str().to_owned()),
        );
        props.insert("label".to_owned(), Value::String(item.title.clone()));
        if let Some(vol) = volume_for_item(item) {
            props.insert("volume".to_owned(), Value::Bool(true));
            props.insert("base_m".to_owned(), json!(vol.base_m));
            props.insert("lower_m".to_owned(), json!(vol.base_m));
            props.insert("source_lower_datum".to_owned(), json!(vol.lower_reference));
            props.insert("source_upper_datum".to_owned(), json!(vol.upper_reference));
            if let Some(top) = vol.top_m {
                props.insert("top_m".to_owned(), json!(top));
                props.insert("upper_m".to_owned(), json!(top));
            }
            props.insert("datum".to_owned(), Value::String(vol.datum.to_owned()));
        }
        mark_selected(&mut props, &item.id, selected_ids, sub_selected_id);
        out.push(json!({
            "type": "Feature",
            "geometry": { "type": "Polygon", "coordinates": [ring] },
            "properties": Value::Object(props),
        }));
    }
}

fn append_badge_features(
    visible: &[&BriefingAttentionItem],
    selected_airports: &HashSet<String>,
    anchored: Option<&HashMap<String, (f64, f64)>>,
    out: &mut Vec<Value>,
) {
    for badge in airport_badges_internal(visible, anchored) {
        let mut props = Map::new();
        props.insert("item_id".to_owned(), Value::String(badge.item_id));
        props.insert("kind".to_owned(), Value::String("airport_badge".to_owned()));
        props.insert("hazard_group".to_owned(), Value::String("notam".to_owned()));
        props.insert("airport".to_owned(), Value::String(badge.airport.clone()));
        props.insert(
            "severity".to_owned(),
            Value::String(badge.severity.as_str().to_owned()),
        );
        props.insert("count".to_owned(), json!(badge.attention_count));
        props.insert("other_count".to_owned(), json!(badge.other_count));
        props.insert("badge_id".to_owned(), Value::String(badge.sprite_id));
        props.insert("sort".to_owned(), json!(sort_rank(badge.severity)));
        if let Some(label) = badge.label {
            props.insert("label".to_owned(), Value::String(label));
        }
        if selected_airports.contains(&airport_key(&badge.airport)) {
            props.insert("selected".to_owned(), Value::Bool(true));
            props.insert("is_selected".to_owned(), Value::Bool(true));
        }
        out.push(point_feature(
            badge.longitude_deg,
            badge.latitude_deg,
            props,
        ));
    }
}

fn append_metar_features(
    visible: &[&BriefingAttentionItem],
    selected_ids: &HashSet<String>,
    sub_selected_id: Option<&str>,
    anchored: Option<&HashMap<String, (f64, f64)>>,
    out: &mut Vec<Value>,
) {
    for &item in visible {
        if item.category != BriefingHazardCategory::Metar {
            continue;
        }
        let Some((lat, lon)) = item_lat_lon(item, anchored) else {
            continue;
        };
        let Some(cat) = item.flight_category.as_ref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let mut props = Map::new();
        props.insert("item_id".to_owned(), Value::String(item.id.clone()));
        props.insert("kind".to_owned(), Value::String("metar_ring".to_owned()));
        props.insert("hazard_group".to_owned(), Value::String("metar".to_owned()));
        props.insert(
            "severity".to_owned(),
            Value::String(item.severity.as_str().to_owned()),
        );
        props.insert("flight_cat".to_owned(), Value::String(cat.clone()));
        props.insert(
            "label".to_owned(),
            Value::String(format!("{} {cat}", item.code)),
        );
        mark_selected(&mut props, &item.id, selected_ids, sub_selected_id);
        out.push(point_feature(lon, lat, props));
    }
}

fn append_passing_features(
    visible: &[&BriefingAttentionItem],
    selected_ids: &HashSet<String>,
    sub_selected_id: Option<&str>,
    out: &mut Vec<Value>,
) {
    for &item in visible {
        if !selected_ids.contains(&item.id) {
            continue;
        }
        let Some(p) = &item.passing else {
            continue;
        };
        let (Some(lat1), Some(lon1), Some(lat2), Some(lon2)) = (
            p.earliest_latitude_deg,
            p.earliest_longitude_deg,
            p.latest_latitude_deg,
            p.latest_longitude_deg,
        ) else {
            continue;
        };
        let mut props = Map::new();
        props.insert("item_id".to_owned(), Value::String(item.id.clone()));
        props.insert(
            "kind".to_owned(),
            Value::String("passing_segment".to_owned()),
        );
        props.insert(
            "severity".to_owned(),
            Value::String(item.severity.as_str().to_owned()),
        );
        mark_selected(&mut props, &item.id, selected_ids, sub_selected_id);
        out.push(json!({
            "type": "Feature",
            "geometry": { "type": "LineString", "coordinates": [[lon1, lat1], [lon2, lat2]] },
            "properties": Value::Object(props),
        }));
    }
}

/// Computes airport badges shared by the 2D map and SVS 3D overlay.
#[must_use]
pub fn airport_badges(
    items: &[BriefingAttentionItem],
    visible_groups: &HashSet<BriefingFilterGroup>,
    item_filters: &HashSet<BriefingItemFilter>,
) -> Vec<BriefingAirportBadge> {
    let visible: Vec<&BriefingAttentionItem> = items
        .iter()
        .filter(|item| {
            visible_groups.contains(&item.category.filter_group())
                && item_filters.contains(&item.item_filter())
                && item.severity != BriefingSeverity::Info
        })
        .collect();
    airport_badges_internal(&visible, None)
}

fn airport_badges_internal(
    visible: &[&BriefingAttentionItem],
    anchored: Option<&HashMap<String, (f64, f64)>>,
) -> Vec<BriefingAirportBadge> {
    let mut groups: HashMap<String, Vec<&BriefingAttentionItem>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for &item in visible {
        if item
            .geometry
            .as_ref()
            .and_then(|g| g.closed_polygon_ring_lon_lat(36))
            .is_some()
            || item_lat_lon(item, anchored).is_none()
            || is_single_point(item)
        {
            continue;
        }
        if matches!(
            item.category,
            BriefingHazardCategory::Notam
                | BriefingHazardCategory::ClosedUnsafeNotam
                | BriefingHazardCategory::Unclassified
        ) {
            let key = airport_key(&item.code);
            if !groups.contains_key(&key) {
                order.push(key.clone());
            }
            groups.entry(key).or_default().push(item);
        }
    }

    order
        .into_iter()
        .filter_map(|key| {
            let group = groups.get(&key)?;
            let worst = *group.iter().min_by_key(|i| i.severity)?;
            let (lat, lon) = item_lat_lon(worst, anchored)?;
            let attention = group
                .iter()
                .filter(|i| i.severity <= BriefingSeverity::Caution)
                .count();
            let other_count = group.len().saturating_sub(attention);
            let has_ddntm = group
                .iter()
                .any(|i| i.sections.iter().any(|s| s == "ddntm"));
            let sprite_id = format!(
                "{}|{}|{}|{}",
                worst.severity.as_str(),
                attention,
                other_count,
                if has_ddntm { 1 } else { 0 }
            );
            Some(BriefingAirportBadge {
                airport: worst.code.clone(),
                item_id: worst.id.clone(),
                latitude_deg: lat,
                longitude_deg: lon,
                severity: worst.severity,
                attention_count: attention,
                other_count,
                has_ddntm,
                label: (worst.severity <= BriefingSeverity::Caution).then(|| headline(worst)),
                sprite_id,
            })
        })
        .collect()
}

/// Computes SVS extruded airspace volume bounds for TFR, UOA, or `AIRSPACE` polygons.
#[must_use]
pub fn volume_for_item(item: &BriefingAttentionItem) -> Option<BriefingVolume> {
    let eligible = item.category == BriefingHazardCategory::Tfr
        || item.sections.iter().any(|s| s == "uoa")
        || item.notam_keyword.as_deref() == Some("AIRSPACE");
    if !eligible {
        return None;
    }
    let alt = item.altitude.as_ref()?;
    let lower = alt.lower_ft?;
    let lower_reference = alt.reference(false);
    let upper_reference = alt.reference(true);
    let unlimited = upper_reference == BriefingAltitudeReference::Unl;
    // Unknown or contradictory vertical limits still have a usable lateral footprint.
    if alt.upper_ft.is_some() == unlimited
        || lower_reference == BriefingAltitudeReference::Unl
        || upper_reference == BriefingAltitudeReference::Sfc
        || alt.upper_ft.is_some_and(|top| top <= lower)
    {
        return None;
    }
    let ft_to_m = 0.3048;
    Some(BriefingVolume {
        lower_reference,
        upper_reference,
        base_m: f64::from(lower) * ft_to_m,
        top_m: alt.upper_ft.map(|top| f64::from(top) * ft_to_m),
        datum: if alt.datum == BriefingAltitudeDatum::Agl {
            "agl"
        } else {
            "msl"
        },
    })
}

/// `KEWR` and `EWR` normalize to `EWR`.
#[must_use]
pub fn airport_key(code: &str) -> String {
    let upper = code.to_ascii_uppercase();
    if upper.len() == 4
        && let Some(stripped) = upper.strip_prefix('K')
    {
        return stripped.to_owned();
    }
    upper
}

fn headline(item: &BriefingAttentionItem) -> String {
    let mut tokens: Vec<&str> = item.encoded_text.split_whitespace().collect();
    if tokens.first().is_some_and(|t| t.starts_with('!')) {
        let drop_n = tokens.len().min(2);
        tokens = tokens.get(drop_n..).unwrap_or(&[]).to_vec();
    }
    let mut out: Vec<&str> = Vec::new();
    for tok in tokens {
        let prefix10: String = tok.chars().take(10).collect();
        if prefix10.len() == 10 && prefix10.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        out.push(tok);
        if out.join(" ").len() >= 34 {
            break;
        }
    }
    let text = out.join(" ");
    if text.is_empty() {
        return item.title.clone();
    }
    crate::ngb::geometry::truncated(&text, 40)
}
