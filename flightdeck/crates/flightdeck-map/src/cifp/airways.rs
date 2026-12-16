//! Enroute airway lookup, forward/reverse segment expansion, and viewport GeoJSON export.

use serde_json::{Value, json};

use crate::flight_plan::{
    FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointTurnDirection, WaypointTurnType,
};

use super::models::CifpAirwaySummary;
use super::parser::{
    CifpDatabase, compare_ident8, map_cifp_waypoint_kind, pad_ident8, read_ascii_trimmed,
    read_i32_le, read_ident8, read_u8, read_u16_le, read_u32_le,
};

struct RawAirwayFix {
    ident: String,
    region: String,
    kind: crate::flight_plan::WaypointKind,
    break_after: bool,
    lat_deg: f64,
    lon_deg: f64,
    min_alt_ft: i32,
}

impl CifpDatabase {
    /// Binary-searches `Table 1` (`airways`) for `raw_route_ident` (`"V3"`, `"J60"`, `"Q75"`, `"T218"`).
    #[must_use]
    pub fn lookup_airway(&self, raw_route_ident: &str) -> Option<CifpAirwaySummary> {
        if self.airway_count == 0 {
            return None;
        }
        let ident = raw_route_ident.trim().to_ascii_uppercase();
        if ident.is_empty() || ident.len() > 8 {
            return None;
        }
        let target_key = pad_ident8(&ident);
        let mut lo = 0_usize;
        let mut hi = self.airway_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let row_off = self.airways_offset.wrapping_add(mid.wrapping_mul(16));
            let cmp = compare_ident8(&self.data, row_off, &target_key);
            if cmp == 0 {
                let fix_count = usize::from(read_u16_le(&self.data, row_off.wrapping_add(10))?);
                let first_fix_index = read_u32_le(&self.data, row_off.wrapping_add(12))? as usize;
                return Some(CifpAirwaySummary {
                    route_ident: ident,
                    fix_count,
                    first_fix_index,
                });
            } else if cmp < 0 {
                lo = mid.wrapping_add(1);
            } else {
                hi = mid;
            }
        }
        None
    }

    /// Expands an airway segment from `entry_ident` to `exit_ident` (forward or reverse),
    /// enforcing ARINC 424 `segment_break_after` continuity.
    #[must_use]
    pub fn expand_airway(
        &self,
        route_ident: &str,
        entry_ident: &str,
        exit_ident: &str,
        include_entry: bool,
    ) -> Option<Vec<FlightPlanWaypoint>> {
        let airway = self.lookup_airway(route_ident)?;
        let from_norm = entry_ident.trim().to_ascii_uppercase();
        let to_norm = exit_ident.trim().to_ascii_uppercase();
        if from_norm.is_empty()
            || to_norm.is_empty()
            || airway.first_fix_index.saturating_add(airway.fix_count) > self.airway_fix_count
        {
            return None;
        }

        let fixes = self.decode_airway_fixes(&airway)?;
        let start_indices: Vec<usize> = fixes
            .iter()
            .enumerate()
            .filter_map(|(i, f)| (f.ident == from_norm).then_some(i))
            .collect();
        let end_indices: Vec<usize> = fixes
            .iter()
            .enumerate()
            .filter_map(|(i, f)| (f.ident == to_norm).then_some(i))
            .collect();

        for &s_idx in &start_indices {
            for &e_idx in &end_indices {
                let lo = s_idx.min(e_idx);
                let hi = s_idx.max(e_idx);
                if lo < hi && (lo..hi).any(|k| fixes.get(k).is_some_and(|f| f.break_after)) {
                    continue;
                }
                let ordered: Vec<usize> = if s_idx <= e_idx {
                    (s_idx..=e_idx).collect()
                } else {
                    (e_idx..=s_idx).rev().collect()
                };
                let slice_iter = ordered.into_iter().skip(usize::from(!include_entry));
                return Some(
                    slice_iter
                        .filter_map(|i| fixes.get(i))
                        .map(|fx| make_airway_waypoint(&airway.route_ident, fx))
                        .collect(),
                );
            }
        }
        None
    }

    fn decode_airway_fixes(&self, airway: &CifpAirwaySummary) -> Option<Vec<RawAirwayFix>> {
        let mut fixes = Vec::with_capacity(airway.fix_count);
        for idx in 0..airway.fix_count {
            let row_off = self
                .airway_fixes_offset
                .wrapping_add(airway.first_fix_index.wrapping_add(idx).wrapping_mul(24));
            let ident = read_ident8(&self.data, row_off);
            let region = read_ascii_trimmed(&self.data, row_off.wrapping_add(8), 2);
            let kind_byte = read_u8(&self.data, row_off.wrapping_add(10))?;
            let break_after = read_u8(&self.data, row_off.wrapping_add(11))? != 0;
            let lat_deg =
                f64::from(read_i32_le(&self.data, row_off.wrapping_add(12))?) / 1_000_000.0;
            let lon_deg =
                f64::from(read_i32_le(&self.data, row_off.wrapping_add(16))?) / 1_000_000.0;
            let min_alt_ft = i32::from(read_u16_le(&self.data, row_off.wrapping_add(20))?) * 100;
            fixes.push(RawAirwayFix {
                ident,
                region,
                kind: map_cifp_waypoint_kind(kind_byte),
                break_after,
                lat_deg,
                lon_deg,
                min_alt_ft,
            });
        }
        Some(fixes)
    }

    /// Exports CIFP enroute airways (`V`/`T`/`J`/`Q`) intersecting `(min_lat..max_lat, min_lon..max_lon)`
    /// as an RFC 7946 `FeatureCollection` JSON string.
    #[must_use]
    pub fn airways_geojson(
        &self,
        min_lat: f64,
        min_lon: f64,
        max_lat: f64,
        max_lon: f64,
        include_low: bool,
        include_high: bool,
    ) -> String {
        if self.airway_count == 0 || (!include_low && !include_high) {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        }
        let mut features: Vec<Value> = Vec::with_capacity(128);
        let max_features = 700_usize;

        for awy_idx in 0..self.airway_count {
            if features.len() >= max_features {
                break;
            }
            self.append_airway_geojson_features(
                awy_idx,
                (min_lat, min_lon, max_lat, max_lon),
                (include_low, include_high),
                max_features,
                &mut features,
            );
        }

        serde_json::to_string(&json!({
            "type": "FeatureCollection",
            "features": features,
        }))
        .unwrap_or_else(|_| "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned())
    }

    fn append_airway_geojson_features(
        &self,
        awy_idx: usize,
        bbox: (f64, f64, f64, f64),
        flags: (bool, bool),
        max_features: usize,
        features: &mut Vec<Value>,
    ) {
        let row_off = self.airways_offset.wrapping_add(awy_idx.wrapping_mul(16));
        let ident = read_ident8(&self.data, row_off);
        let Some(first_char) = ident.chars().next() else {
            return;
        };
        let is_high = matches!(first_char, 'J' | 'Q');
        if (is_high && !flags.1) || (!is_high && !flags.0) {
            return;
        }
        let family = match first_char {
            'T' => "rnav_low",
            'J' => "jet",
            'Q' => "rnav_high",
            _ => "victor",
        };
        let Some(fix_cnt) = read_u16_le(&self.data, row_off.wrapping_add(10)).map(usize::from)
        else {
            return;
        };
        let Some(first_idx) = read_u32_le(&self.data, row_off.wrapping_add(12)).map(|v| v as usize)
        else {
            return;
        };
        if fix_cnt < 2 || first_idx.saturating_add(fix_cnt) > self.airway_fix_count {
            return;
        }

        let segments = self.collect_visible_airway_segments(first_idx, fix_cnt, bbox);
        for coords in segments {
            if features.len() >= max_features {
                break;
            }
            features.push(json!({
                "type": "Feature",
                "properties": {
                    "ident": ident,
                    "family": family,
                    "is_high": is_high,
                },
                "geometry": {
                    "type": "LineString",
                    "coordinates": coords,
                },
            }));
        }
    }

    fn collect_visible_airway_segments(
        &self,
        first_idx: usize,
        fix_cnt: usize,
        bbox: (f64, f64, f64, f64),
    ) -> Vec<Vec<[f64; 2]>> {
        let mut segments: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut current: Vec<[f64; 2]> = Vec::new();
        let mut any_in_view = false;

        for i in 0..fix_cnt {
            let fx_off = self
                .airway_fixes_offset
                .wrapping_add(first_idx.wrapping_add(i).wrapping_mul(24));
            let brk = read_u8(&self.data, fx_off.wrapping_add(11)).is_some_and(|v| v != 0);
            let Some(lat_i) = read_i32_le(&self.data, fx_off.wrapping_add(12)) else {
                continue;
            };
            let Some(lon_i) = read_i32_le(&self.data, fx_off.wrapping_add(16)) else {
                continue;
            };
            let lat = f64::from(lat_i) / 1_000_000.0;
            let lon = f64::from(lon_i) / 1_000_000.0;
            if lat.abs() <= 90.0 && lon.abs() <= 180.0 {
                if current
                    .last()
                    .and_then(|p| p.first())
                    .is_some_and(|&prev_lon| (lon - prev_lon).abs() > 170.0)
                {
                    flush_segment(&mut segments, &mut current, &mut any_in_view);
                }
                current.push([lon, lat]);
                if point_in_padded_view(lat, lon, bbox) {
                    any_in_view = true;
                }
            }
            if brk {
                flush_segment(&mut segments, &mut current, &mut any_in_view);
            }
        }
        flush_segment(&mut segments, &mut current, &mut any_in_view);
        segments
    }
}

fn flush_segment(
    segments: &mut Vec<Vec<[f64; 2]>>,
    current: &mut Vec<[f64; 2]>,
    any_in_view: &mut bool,
) {
    if current.len() >= 2 && *any_in_view {
        segments.push(core::mem::take(current));
    } else {
        current.clear();
    }
    *any_in_view = false;
}

fn point_in_padded_view(lat: f64, lon: f64, bbox: (f64, f64, f64, f64)) -> bool {
    let (min_lat, min_lon, max_lat, max_lon) = bbox;
    let pad_lat_lo = (min_lat - 1.5).max(-85.0);
    let pad_lat_hi = (max_lat + 1.5).min(85.0);
    let wraps = min_lon > max_lon;
    let in_lon = if wraps {
        lon >= (min_lon - 2.0) || lon <= (max_lon + 2.0)
    } else {
        lon >= (min_lon - 2.0) && lon <= (max_lon + 2.0)
    };
    lat >= pad_lat_lo && lat <= pad_lat_hi && in_lon
}

fn make_airway_waypoint(route_ident: &str, fx: &RawAirwayFix) -> FlightPlanWaypoint {
    let mea_label = if fx.min_alt_ft > 0 {
        format!("MEA {} FT", fx.min_alt_ft)
    } else {
        String::new()
    };
    FlightPlanWaypoint {
        id: String::new(),
        point_key: format!("cifp-awy:{route_ident}:{}", fx.ident),
        ident: fx.ident.clone(),
        kind: fx.kind,
        name: format!("Airway {route_ident}"),
        region: fx.region.clone(),
        latitude_deg: fx.lat_deg,
        longitude_deg: fx.lon_deg,
        altitude_datum_m: 0.0,
        runways: Vec::new(),
        airway_or_procedure_tag: route_ident.to_owned(),
        altitude_constraint_tag: mea_label,
        altitude_constraint: WaypointAltitudeConstraint::None,
        turn_type: WaypointTurnType::FlyBy,
        turn_direction: WaypointTurnDirection::Auto,
        procedure_role_tag: String::new(),
        is_missed_approach: false,
    }
}
