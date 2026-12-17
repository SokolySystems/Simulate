//! `PMTiles` v3 Hilbert addressing, directory varint parsing, point-in-polygon, and GeoJSON outlines.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use flate2::read::GzDecoder;
use flightbag_core::{AirspacePolygon, AltitudeDatum, VerticalLimit};
use flightdeck_link::error::FlightDeckError;
use world_core::GeodeticPosition;

use super::super::pmtiles::{CeilingSource, TerrainLimits};
use super::super::pmtiles_wire::{pm_err, read_varint};

pub(in crate::airspace) const METRES_PER_NM: f64 = 1_852.0;
const EARTH_RADIUS_M: f64 = 6_371_000.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct DirEntry {
    pub(super) tile_id: u64,
    pub(super) offset: u64,
    pub(super) length: u32,
    pub(super) run_length: u32,
}

pub(super) fn binary_search_dir(entries: &[DirEntry], tile_id: u64) -> Option<DirEntry> {
    if entries.is_empty() {
        return None;
    }
    let idx = entries.partition_point(|e| e.tile_id <= tile_id);
    let cand = entries.get(idx.checked_sub(1)?)?;
    if cand.run_length == 0 {
        return Some(*cand);
    }
    let end_id = cand.tile_id.saturating_add(u64::from(cand.run_length));
    if tile_id < end_id { Some(*cand) } else { None }
}

pub(super) fn parse_directory(bytes: &[u8]) -> Result<Vec<DirEntry>, FlightDeckError> {
    let mut c = 0_usize;
    let count = usize::try_from(read_varint(bytes, &mut c)?).unwrap_or(0);
    let mut tile_ids = Vec::with_capacity(count);
    let mut last_id = 0_u64;
    for _ in 0..count {
        last_id = last_id.saturating_add(read_varint(bytes, &mut c)?);
        tile_ids.push(last_id);
    }
    let mut run_lengths = Vec::with_capacity(count);
    for _ in 0..count {
        run_lengths.push(u32::try_from(read_varint(bytes, &mut c)?).unwrap_or(0));
    }
    let mut lengths = Vec::with_capacity(count);
    for _ in 0..count {
        lengths.push(u32::try_from(read_varint(bytes, &mut c)?).unwrap_or(0));
    }
    let mut entries = Vec::with_capacity(count);
    let mut last_off = 0_u64;
    let mut last_len = 0_u64;
    for i in 0..count {
        let raw_off = read_varint(bytes, &mut c)?;
        let offset = if raw_off == 0 {
            last_off.saturating_add(last_len)
        } else {
            raw_off.saturating_sub(1)
        };
        let length = lengths.get(i).copied().unwrap_or(0);
        let run_length = run_lengths.get(i).copied().unwrap_or(0);
        let tile_id = tile_ids.get(i).copied().unwrap_or(0);
        last_off = offset;
        last_len = u64::from(length);
        entries.push(DirEntry {
            tile_id,
            offset,
            length,
            run_length,
        });
    }
    Ok(entries)
}

pub(super) fn read_slice_at(
    file: &mut File,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, FlightDeckError> {
    let len_usize = usize::try_from(len).map_err(|e| pm_err(e.to_string()))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| pm_err(e.to_string()))?;
    let mut buf = vec![0_u8; len_usize];
    file.read_exact(&mut buf)
        .map_err(|e| pm_err(e.to_string()))?;
    Ok(buf)
}

pub(super) fn maybe_gunzip(bytes: &[u8], compression: u8) -> Result<Vec<u8>, FlightDeckError> {
    if compression != 2 {
        return Ok(bytes.to_vec());
    }
    let mut dec = GzDecoder::new(bytes);
    let mut out = Vec::new();
    dec.read_to_end(&mut out)
        .map_err(|e| pm_err(e.to_string()))?;
    Ok(out)
}

pub(super) fn lon_lat_to_tile(lon_deg: f64, lat_deg: f64, zoom: u8) -> (u32, u32) {
    let n = f64::from(1_u32 << zoom.min(20));
    let x_f = ((lon_deg + 180.0) / 360.0) * n;
    let lat_r = lat_deg.clamp(-85.051_129, 85.051_129).to_radians();
    let y_f = (1.0 - (lat_r.tan() + 1.0 / lat_r.cos()).ln() / core::f64::consts::PI) * 0.5 * n;
    let max_i = (1_u32 << zoom.min(20)).saturating_sub(1);
    let tx = (x_f.floor() as i64).clamp(0, i64::from(max_i)) as u32;
    let ty = (y_f.floor() as i64).clamp(0, i64::from(max_i)) as u32;
    (tx, ty)
}

pub(super) fn zxy_to_tile_id(zoom: u8, mut x: u32, mut y: u32) -> u64 {
    let z = u32::from(zoom.min(24));
    let base = ((1_u64 << (2 * z)) - 1) / 3;
    let n = 1_u32 << z;
    let mut d = 0_u64;
    let mut s = n >> 1;
    while s > 0 {
        let rx = u32::from((x & s) > 0);
        let ry = u32::from((y & s) > 0);
        d = d.saturating_add(u64::from(s) * u64::from(s) * u64::from((3 * rx) ^ ry));
        if ry == 0 {
            if rx == 1 {
                x = (n - 1).saturating_sub(x);
                y = (n - 1).saturating_sub(y);
            }
            core::mem::swap(&mut x, &mut y);
        }
        s >>= 1;
    }
    base.saturating_add(d)
}

pub(in crate::airspace) fn point_in_polygons(
    polys: &[AirspacePolygon],
    lat_deg: f64,
    lon_deg: f64,
) -> bool {
    polys.iter().any(|poly| {
        point_in_ring(&poly.exterior, lat_deg, lon_deg)
            && !poly
                .interiors
                .iter()
                .any(|hole| point_in_ring(hole, lat_deg, lon_deg))
    })
}

fn point_in_ring(ring: &[GeodeticPosition], lat: f64, lon: f64) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut prev = ring.last();
    for cur in ring {
        if let Some(p) = prev {
            let (yi, xi) = (cur.latitude_deg, cur.longitude_deg);
            let (yj, xj) = (p.latitude_deg, p.longitude_deg);
            if (yi > lat) != (yj > lat) {
                let x_hit = (xj - xi) * (lat - yi) / ((yj - yi) + 1e-18) + xi;
                if lon < x_hit {
                    inside = !inside;
                }
            }
        }
        prev = Some(cur);
    }
    inside
}

pub(in crate::airspace) fn polygons_centroid(polys: &[AirspacePolygon]) -> Option<(f64, f64)> {
    let ring = &polys.first()?.exterior;
    if ring.is_empty() {
        return None;
    }
    let c = ring.len() as f64;
    let lat = ring.iter().map(|p| p.latitude_deg).sum::<f64>() / c;
    let lon = ring.iter().map(|p| p.longitude_deg).sum::<f64>() / c;
    Some((lat, lon))
}

const METRES_PER_FOOT: f64 = 0.3048;

pub(in crate::airspace) struct OutlineGeoJsonProps<'a> {
    pub(in crate::airspace) class_code: &'a str,
    pub(in crate::airspace) lower: VerticalLimit,
    pub(in crate::airspace) upper: VerticalLimit,
    pub(in crate::airspace) terrain_limits: TerrainLimits,
    pub(in crate::airspace) ceiling_source: CeilingSource,
    pub(in crate::airspace) transition: Option<VerticalLimit>,
}

pub(in crate::airspace) fn polygons_to_outline_geojson(
    polys: &[&AirspacePolygon],
    props: OutlineGeoJsonProps<'_>,
) -> String {
    let escaped_cls = props.class_code.replace('\\', "\\\\").replace('"', "\\\"");
    let lower_m = f64::from(props.lower.value_ft) * METRES_PER_FOOT;
    let upper_m = f64::from(props.upper.value_ft) * METRES_PER_FOOT;
    let lower_datum = props.lower.datum.renderer_datum();
    let upper_datum = props.upper.datum.renderer_datum();
    let source_lower = props.lower.datum.tag();
    let source_upper = props.ceiling_source.tag(props.upper.datum);
    let display_m = props.transition.map_or(upper_m, |l| l.metres());
    let display_datum = props
        .transition
        .map_or(upper_datum, |l| l.datum.renderer_datum());
    let has_floor_rim = props.lower.datum != AltitudeDatum::Surface
        && !(props.lower.value_ft == 0 && lower_datum == "agl");
    let mut extra = format!(
        ",\"lower_exclusive\":{},\"upper_exclusive\":{}",
        props.lower.exclusive, props.upper.exclusive
    );
    for (role, clearance) in [
        ("lower", props.terrain_limits.lower_min_agl_ft),
        ("upper", props.terrain_limits.upper_min_agl_ft),
    ] {
        if let Some(ft) = clearance {
            extra.push_str(&format!(",\"{role}_min_agl_ft\":{ft}"));
        }
    }
    let out = format!(
        concat!(
            "{{\"type\":\"FeatureCollection\",\"features\":[{{\"type\":\"Feature\",\"properties\":{{",
            "\"class_code\":\"{0}\",\"class\":\"{0}\",\"part\":\"full\",",
            "\"lower_m\":{1:.2},\"upper_m\":{2:.2},\"lower_datum\":\"{3}\",\"upper_datum\":\"{4}\",",
            "\"source_lower_datum\":\"{5}\",\"source_upper_datum\":\"{6}\",",
            "\"display_upper_m\":{7:.2},\"display_upper_datum\":\"{8}\",\"has_floor_rim\":{9}{10}",
            "}},\"geometry\":{{\"type\":\"MultiPolygon\",\"coordinates\":["
        ),
        escaped_cls,
        lower_m,
        upper_m,
        lower_datum,
        upper_datum,
        source_lower,
        source_upper,
        display_m,
        display_datum,
        has_floor_rim,
        extra
    );
    finish_outline(out, polys)
}

/// ARB_SEG describes the horizontal boundary of a structure without numeric vertical limits.
pub(in crate::airspace) fn regional_outline(
    polys: &[&AirspacePolygon],
    class: &str,
    structure: &str,
) -> String {
    let props = serde_json::json!({
        "class_code":class, "class":class, "altitude_structure":structure
    });
    let out = format!(
        r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","properties":{props},"geometry":{{"type":"MultiPolygon","coordinates":["#
    );
    finish_outline(out, polys)
}

fn finish_outline(mut out: String, polys: &[&AirspacePolygon]) -> String {
    for (pi, poly) in polys.iter().enumerate() {
        if pi > 0 {
            out.push(',');
        }
        out.push('[');
        append_ring_json(&mut out, &poly.exterior);
        for hole in &poly.interiors {
            out.push(',');
            append_ring_json(&mut out, hole);
        }
        out.push(']');
    }
    out.push_str("]}}]}");
    out
}

fn append_ring_json(out: &mut String, ring: &[GeodeticPosition]) {
    out.push('[');
    for (i, pt) in ring.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{:.5},{:.5}]", pt.longitude_deg, pt.latitude_deg));
    }
    if let (Some(first), Some(last)) = (ring.first(), ring.last())
        && ((first.latitude_deg - last.latitude_deg).abs() > 1e-6
            || (first.longitude_deg - last.longitude_deg).abs() > 1e-6)
    {
        out.push_str(&format!(
            ",[{:.5},{:.5}]",
            first.longitude_deg, first.latitude_deg
        ));
    }
    out.push(']');
}

pub(in crate::airspace) fn format_alt_summary(
    lo: i32,
    lo_d: AltitudeDatum,
    hi: i32,
    hi_d: AltitudeDatum,
) -> String {
    format_alt_summary_exclusive(
        VerticalLimit {
            value_ft: lo,
            datum: lo_d,
            exclusive: false,
        },
        VerticalLimit {
            value_ft: hi,
            datum: hi_d,
            exclusive: false,
        },
        TerrainLimits::default(),
        CeilingSource::Defined,
    )
}

pub(in crate::airspace) fn format_alt_summary_exclusive(
    lower: VerticalLimit,
    upper: VerticalLimit,
    terrain: TerrainLimits,
    ceiling_source: CeilingSource,
) -> String {
    let lo = limit_text(lower, terrain.lower_min_agl_ft, ">");
    match ceiling_source {
        CeilingSource::AndAbove => format!("{lo} and above"),
        CeilingSource::Unspecified => format!("{lo} - ceiling unspecified"),
        CeilingSource::Defined => {
            let hi = limit_text(upper, terrain.upper_min_agl_ft, "<");
            format!("{lo} - {hi}")
        }
    }
}

fn limit_text(limit: VerticalLimit, minimum: Option<i32>, sign: &str) -> String {
    let ft = limit.value_ft;
    let mut value = match limit.datum {
        AltitudeDatum::Surface => "SFC".to_owned(),
        AltitudeDatum::Agl if ft == 0 => "SFC".to_owned(),
        AltitudeDatum::Unlimited => return "UNL".to_owned(),
        AltitudeDatum::FlightLevel => format!("FL{}", ft / 100),
        datum => format!(
            "{}' {}",
            format_commas(ft),
            datum.tag().to_ascii_uppercase()
        ),
    };
    if let Some(agl) = minimum {
        value = format!("MAX({value}, {}' AGL)", format_commas(agl));
    }
    if limit.exclusive {
        value.insert_str(0, sign);
    }
    value
}

pub(super) fn format_commas(n: i32) -> String {
    let abs = n.unsigned_abs();
    let prefix = if n < 0 { "-" } else { "" };
    if abs >= 1_000 {
        format!("{prefix}{},{:03}", abs / 1_000, abs % 1_000)
    } else {
        format!("{n}")
    }
}

pub(in crate::airspace) fn great_circle_m(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> f64 {
    let (lat1, lat2) = (lat1_deg.to_radians(), lat2_deg.to_radians());
    let dlat = lat2 - lat1;
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let s1 = (dlat * 0.5).sin();
    let s2 = (dlon * 0.5).sin();
    let h = s1 * s1 + lat1.cos() * lat2.cos() * s2 * s2;
    2.0 * EARTH_RADIUS_M * h.clamp(0.0, 1.0).sqrt().asin()
}
