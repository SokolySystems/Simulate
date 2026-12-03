//! Idempotent default MapLibre boundary and place filter policy for local and remote styles.

use serde_json::{Map, Value, json};

#[cfg(test)]
mod tests;

/// GeoJSON source ID for the internationally recognized Ukraine-Russia Kerch Strait boundary overlay.
pub const KERCH_BORDER_SOURCE_ID: &str = "policy-ua-ru-kerch-border";

/// Layer ID for the injected Kerch Strait international country boundary line.
pub const KERCH_BORDER_LAYER_ID: &str = "policy-ua-ru-kerch-border-line";

/// Returns the default `"place"` exclusion filter clauses (preserving `"Autonomous Republic of Crimea"`).
#[must_use]
pub fn place_filter_clauses() -> [Value; 3] {
    [
        json!(["!=", ["get", "name:en"], "Republic of Crimea"]),
        json!(["!=", ["get", "name_en"], "Republic of Crimea"]),
        json!(["!=", ["get", "name"], "Республика Крым"]),
    ]
}

/// Returns the default disputed `"boundary"` filter clauses.
#[must_use]
pub fn disputed_boundary_filter_clauses() -> [Value; 1] {
    [json!([
        "!",
        ["in", ["get", "claimed_by"], ["literal", ["RU", "UA"]]]
    ])]
}

/// Returns the default regular (non-disputed) `"boundary"` filter clauses.
#[must_use]
pub fn regular_boundary_filter_clauses() -> [Value; 3] {
    [
        json!(["!=", ["get", "maritime"], 1]),
        json!(["!=", ["get", "disputed"], 1]),
        json!(["!", ["has", "claimed_by"]]),
    ]
}

/// Returns the GeoJSON source definition for the Ukraine-Russia Kerch Strait international border.
#[must_use]
pub fn kerch_border_source() -> Value {
    json!({
        "type": "geojson",
        "maxzoom": 12,
        "data": {
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "id": 900001,
                    "properties": {
                        "admin_level": 2,
                        "adm0_l": "UKR",
                        "adm0_r": "RUS",
                        "disputed": 0,
                        "maritime": 0
                    },
                    "geometry": {
                        "type": "LineString",
                        "coordinates": [
                            [36.66859, 45.62652],
                            [36.68159, 45.45661],
                            [36.66352, 45.35993],
                            [36.62275, 45.32801],
                            [36.60301, 45.30939],
                            [36.59370, 45.28238],
                            [36.59417, 45.25253],
                            [36.58593, 45.24416],
                            [36.55426, 45.22171],
                            [36.53057, 45.19922],
                            [36.53400, 45.17526],
                            [36.54293, 45.13410],
                            [36.56799, 45.05073],
                            [36.59821, 44.96844],
                            [36.60988, 44.94074]
                        ]
                    }
                }
            ]
        }
    })
}

/// Merges `extra` filter clauses into `existing` with flat `"all"` flattening and structural deduplication.
#[must_use]
pub fn and_filter(existing: Option<&Value>, extra: &[Value]) -> Option<Value> {
    let mut is_compound_all = false;
    let existing_clauses: &[Value] = match existing {
        Some(Value::Array(arr)) if arr.first().and_then(Value::as_str) == Some("all") => {
            is_compound_all = true;
            arr.get(1..).unwrap_or(&[])
        }
        Some(single) => std::slice::from_ref(single),
        None => &[],
    };

    let mut missing: Vec<Value> = Vec::new();
    for clause in extra {
        let already_in_existing = existing_clauses.iter().any(|item| item == clause);
        let already_in_missing = missing.iter().any(|item| item == clause);
        if !already_in_existing && !already_in_missing {
            missing.push(clause.clone());
        }
    }

    let Some(orig) = existing else {
        return match missing.len() {
            0 => None,
            1 => missing.into_iter().next(),
            _ => {
                let mut combined = Vec::with_capacity(1 + missing.len());
                combined.push(Value::String("all".to_owned()));
                combined.extend(missing);
                Some(Value::Array(combined))
            }
        };
    };

    if missing.is_empty() {
        return Some(orig.clone());
    }

    if is_compound_all {
        let mut combined = existing_clauses.to_vec();
        combined.insert(0, Value::String("all".to_owned()));
        combined.extend(missing);
        return Some(Value::Array(combined));
    }

    let mut wrapped = Vec::with_capacity(2 + missing.len());
    wrapped.push(Value::String("all".to_owned()));
    wrapped.push(orig.clone());
    wrapped.extend(missing);
    Some(Value::Array(wrapped))
}

fn is_disputed_boundary_layer(layer: &Map<String, Value>) -> bool {
    if layer.get("id").and_then(Value::as_str) == Some("boundary_disputed") {
        return true;
    }
    let disputed_pred = json!(["==", ["get", "disputed"], 1]);
    match layer.get("filter") {
        Some(filter) if *filter == disputed_pred => true,
        Some(Value::Array(arr)) if arr.first().and_then(Value::as_str) == Some("all") => {
            arr.get(1..).unwrap_or(&[]).contains(&disputed_pred)
        }
        _ => false,
    }
}

fn is_regular_country_boundary_layer(layer: &Map<String, Value>) -> bool {
    if layer.get("source-layer").and_then(Value::as_str) != Some("boundary")
        || layer.get("type").and_then(Value::as_str) != Some("line")
        || is_disputed_boundary_layer(layer)
    {
        return false;
    }
    let pred_get = json!(["==", ["get", "admin_level"], 2]);
    let pred_legacy = json!(["==", "admin_level", 2]);
    let matches = |clause: &Value| *clause == pred_get || *clause == pred_legacy;
    match layer.get("filter") {
        Some(Value::Array(arr)) if arr.first().and_then(Value::as_str) == Some("all") => {
            arr.get(1..).unwrap_or(&[]).iter().any(matches)
        }
        Some(single) => matches(single),
        None => false,
    }
}

fn build_kerch_border_layer(country_layers: &[(usize, &Map<String, Value>)]) -> Option<Value> {
    let (_, template) = country_layers.last()?;
    let default_paint = json!({
        "line-color": "#526a87",
        "line-width": 1.0,
        "line-opacity": 0.8
    });
    let default_layout = json!({
        "line-cap": "round",
        "line-join": "round"
    });
    let mut layer = Map::new();
    layer.insert(
        "id".to_owned(),
        Value::String(KERCH_BORDER_LAYER_ID.to_owned()),
    );
    layer.insert("type".to_owned(), Value::String("line".to_owned()));
    layer.insert(
        "source".to_owned(),
        Value::String(KERCH_BORDER_SOURCE_ID.to_owned()),
    );
    layer.insert(
        "paint".to_owned(),
        template.get("paint").cloned().unwrap_or(default_paint),
    );
    layer.insert(
        "layout".to_owned(),
        template.get("layout").cloned().unwrap_or(default_layout),
    );

    let min_zooms: Vec<f64> = country_layers
        .iter()
        .filter_map(|(_, item)| item.get("minzoom").and_then(Value::as_f64))
        .collect();
    if min_zooms.len() == country_layers.len()
        && let Some(min_zoom) = min_zooms.iter().copied().reduce(f64::min)
        && let Some(num) = serde_json::Number::from_f64(min_zoom)
    {
        layer.insert("minzoom".to_owned(), Value::Number(num));
    }

    let max_zooms: Vec<f64> = country_layers
        .iter()
        .filter_map(|(_, item)| item.get("maxzoom").and_then(Value::as_f64))
        .collect();
    if max_zooms.len() == country_layers.len()
        && let Some(max_zoom) = max_zooms.iter().copied().reduce(f64::max)
        && let Some(num) = serde_json::Number::from_f64(max_zoom)
    {
        layer.insert("maxzoom".to_owned(), Value::Number(num));
    }

    Some(Value::Object(layer))
}

fn inject_kerch_country_border(style: &mut Value) {
    let Some(style_obj) = style.as_object_mut() else {
        return;
    };
    let Some(layers) = style_obj.get_mut("layers").and_then(Value::as_array_mut) else {
        return;
    };
    layers.retain(|item| item.get("id").and_then(Value::as_str) != Some(KERCH_BORDER_LAYER_ID));

    let country_layers: Vec<(usize, &Map<String, Value>)> = layers
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let map = item.as_object()?;
            is_regular_country_boundary_layer(map).then_some((idx, map))
        })
        .collect();

    let Some((last_idx, _)) = country_layers.last().copied() else {
        return;
    };
    let Some(border_layer) = build_kerch_border_layer(&country_layers) else {
        return;
    };
    layers.insert(last_idx.saturating_add(1), border_layer);

    if !style_obj.get("sources").is_some_and(Value::is_object) {
        style_obj.insert("sources".to_owned(), Value::Object(Map::new()));
    }
    if let Some(sources) = style_obj.get_mut("sources").and_then(Value::as_object_mut) {
        sources.insert(KERCH_BORDER_SOURCE_ID.to_owned(), kerch_border_source());
    }
}

/// Applies the idempotent default place and boundary filter policy in-place to a MapLibre style JSON object.
pub fn apply_default_style_policy(style: &mut Value) {
    if let Some(layers) = style.get_mut("layers").and_then(Value::as_array_mut) {
        let place_clauses = place_filter_clauses();
        let disputed_clauses = disputed_boundary_filter_clauses();
        let regular_clauses = regular_boundary_filter_clauses();

        for layer_val in layers.iter_mut() {
            let Some(layer) = layer_val.as_object_mut() else {
                continue;
            };
            let extra: Option<&[Value]> = match layer.get("source-layer").and_then(Value::as_str) {
                Some("place") => Some(&place_clauses),
                Some("boundary") => {
                    if is_disputed_boundary_layer(layer) {
                        Some(&disputed_clauses)
                    } else {
                        Some(&regular_clauses)
                    }
                }
                _ => None,
            };
            if let Some(clauses) = extra
                && let Some(merged) = and_filter(layer.get("filter"), clauses)
            {
                layer.insert("filter".to_owned(), merged);
            }
        }
    }
    inject_kerch_country_border(style);
}
