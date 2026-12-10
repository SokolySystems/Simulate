//! MVT v2.1 bridge extraction from `transportation` and `aeroway` layers.

use super::{
    TagVal, WireCursor, decode_polygon_rings, read_feature_parts, read_layer_parts, signed_area,
    zigzag_i64,
};

/// One decoded OSM bridge deck polyline or polygon in tile local coords (`[0, extent]^2`, `+Y` down).
#[derive(Clone, Debug)]
pub(crate) struct MvtBridgeSegment {
    pub(crate) points: Vec<[f64; 2]>,
    pub(crate) extent: f64,
    pub(crate) half_width_m: f64,
    pub(crate) is_polygon: bool,
}

pub(super) fn decode_bridge_layer(
    layer_bytes: &[u8],
    is_aeroway: bool,
    out: &mut Vec<MvtBridgeSegment>,
) {
    let parts = read_layer_parts(layer_bytes);
    for feat in parts.feature_slices {
        decode_bridge_feature(
            feat,
            parts.extent,
            &parts.keys,
            &parts.values,
            is_aeroway,
            out,
        );
    }
}

fn decode_bridge_feature(
    bytes: &[u8],
    extent: f64,
    keys: &[String],
    values: &[TagVal],
    is_aeroway: bool,
    out: &mut Vec<MvtBridgeSegment>,
) {
    let Some(feat) = read_feature_parts(bytes) else {
        return;
    };
    if feat.geom_bytes.is_empty() || (feat.geom_type != 2 && feat.geom_type != 3) {
        return;
    }
    let Some(half_width_m) = bridge_half_width_m(feat.tags_bytes, keys, values, is_aeroway) else {
        return;
    };
    if feat.geom_type == 3 {
        let rings = decode_polygon_rings(feat.geom_bytes);
        for ring in rings {
            if ring.len() >= 3 && signed_area(&ring) > 0.0 {
                out.push(MvtBridgeSegment {
                    points: ring,
                    extent,
                    half_width_m,
                    is_polygon: true,
                });
            }
        }
        return;
    }
    for line in decode_linestrings(feat.geom_bytes) {
        if line.len() >= 2 {
            out.push(MvtBridgeSegment {
                points: line,
                extent,
                half_width_m,
                is_polygon: false,
            });
        }
    }
}

fn bridge_half_width_m(
    tags_bytes: &[u8],
    keys: &[String],
    values: &[TagVal],
    is_aeroway: bool,
) -> Option<f64> {
    let mut is_bridge = false;
    let mut is_tunnel_or_ford = false;
    let mut layer_lvl = 0_i64;
    let mut is_ramp = false;
    let mut class_name: Option<&str> = None;

    let mut cursor = WireCursor::new(tags_bytes);
    while !cursor.is_eof() {
        let Some(k_idx) = cursor.read_varint().and_then(|v| usize::try_from(v).ok()) else {
            break;
        };
        let Some(v_idx) = cursor.read_varint().and_then(|v| usize::try_from(v).ok()) else {
            break;
        };
        let (Some(key), Some(val)) = (keys.get(k_idx), values.get(v_idx)) else {
            continue;
        };
        match (key.as_str(), val) {
            ("brunnel", TagVal::Str(s)) if s == "bridge" => is_bridge = true,
            ("brunnel", TagVal::Str(s)) if s == "tunnel" || s == "ford" => is_tunnel_or_ford = true,
            ("bridge", TagVal::Int(1) | TagVal::Bool(true)) => is_bridge = true,
            ("bridge", TagVal::Str(s)) if s != "no" && s != "0" => is_bridge = true,
            ("layer", TagVal::Int(v)) => layer_lvl = *v,
            ("ramp", TagVal::Int(1) | TagVal::Bool(true)) => is_ramp = true,
            ("class", TagVal::Str(c)) => class_name = Some(c.as_str()),
            _ => {}
        }
    }

    if is_tunnel_or_ford {
        return None;
    }
    let class_str = class_name.unwrap_or("");
    let elevated_road = !is_aeroway && layer_lvl >= 1 && is_bridge_road_or_rail(class_str);
    if !is_bridge && !elevated_road {
        return None;
    }
    if is_aeroway {
        return Some(18.0);
    }
    let width = match class_str {
        "motorway" => {
            if is_ramp {
                14.0
            } else {
                22.0
            }
        }
        "trunk" => 16.0,
        "primary" => 13.0,
        "secondary" => 10.5,
        "tertiary" | "minor" | "unclassified" | "service" => 8.5,
        "rail" | "transit" => 9.5,
        _ => 6.0,
    };
    Some(width)
}

fn is_bridge_road_or_rail(class_str: &str) -> bool {
    matches!(
        class_str,
        "motorway"
            | "trunk"
            | "primary"
            | "secondary"
            | "tertiary"
            | "minor"
            | "unclassified"
            | "service"
            | "rail"
            | "transit"
    )
}

fn decode_linestrings(geom_bytes: &[u8]) -> Vec<Vec<[f64; 2]>> {
    let mut cursor = WireCursor::new(geom_bytes);
    let mut lines = Vec::new();
    let mut current: Vec<[f64; 2]> = Vec::new();
    let (mut cx, mut cy) = (0_i64, 0_i64);

    while !cursor.is_eof() {
        let Some(cmd_int) = cursor.read_varint() else {
            break;
        };
        let cmd_id = cmd_int & 0x7;
        let count = cmd_int >> 3;
        match cmd_id {
            1 => {
                for i in 0..count {
                    let (Some(dx), Some(dy)) = (cursor.read_varint(), cursor.read_varint()) else {
                        return lines;
                    };
                    if i == 0 && current.len() >= 2 {
                        lines.push(std::mem::take(&mut current));
                    } else if i == 0 {
                        current.clear();
                    }
                    cx = cx.wrapping_add(zigzag_i64(dx));
                    cy = cy.wrapping_add(zigzag_i64(dy));
                    current.push([cx as f64, cy as f64]);
                }
            }
            2 => {
                for _ in 0..count {
                    let (Some(dx), Some(dy)) = (cursor.read_varint(), cursor.read_varint()) else {
                        return lines;
                    };
                    cx = cx.wrapping_add(zigzag_i64(dx));
                    cy = cy.wrapping_add(zigzag_i64(dy));
                    current.push([cx as f64, cy as f64]);
                }
            }
            7 => {
                if current.len() >= 2 {
                    lines.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
            _ => return lines,
        }
    }
    if current.len() >= 2 {
        lines.push(current);
    }
    lines
}
