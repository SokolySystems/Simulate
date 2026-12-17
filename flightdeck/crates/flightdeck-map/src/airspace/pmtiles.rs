//! Pure-Rust `PMTiles` v3 127-byte header reader and Mapbox Vector Tile 2.1 `airspace` decoder.
//!
//! Reads compiled `Flightbag` `airspace.pmtiles` headers and uncompressed `.mvt` tile payloads
//! into [`flightbag_core::AirspaceVolume`] values without external protobuf/archive dependencies.

use super::pmtiles_wire::{
    PmResult, read_fixed, read_len_bytes, read_packed_varints, read_varint, skip_field,
};
use core::f64::consts::PI;
use flightbag_core::{
    AirspaceClassification, AirspacePolygon, AirspaceVolume, AltitudeDatum,
    ControlledAirspaceClass, ControlledLocalType, SuaKind, VerticalLimit,
};
use world_core::GeodeticPosition;

use flightdeck_link::error::FlightDeckError;

pub use super::pmtiles_wire::{PmTilesHeader, parse_pmtiles_header};

/// Decoded MVT 2.1 `airspace` polygon feature paired with its unmangled `airspace_key` and tags.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedAirspaceFeature {
    /// Extrudable 3D airspace volume with `controlling_agency` and `hours_of_use`.
    pub volume: AirspaceVolume,
    /// Raw MVT `airspace_key` without manifold `part` / tile coordinates.
    pub raw_airspace_key: String,
    /// MVT 3D manifold part tag (`"full"`, `"walls"`, `"floor"`, `"roof"`).
    pub part: String,
    /// Published sector ceiling in feet when encoded by `Flightbag`, else `None`.
    pub sector_upper_ft: Option<i32>,
    /// Compact encoded VHF frequency list (`"mhz|role|callsign|sector;..."`), if embedded.
    pub freqs_raw: String,
    /// Optional FAA NASR operational notes embedded in MVT tiles (`TWR8`/`TWR6`).
    pub notes: String,
    /// Whether this feature is a continental/enroute Class E blanket.
    pub is_enroute_blanket: bool,
    /// Effective display ceiling datum (`msl`, `agl`, etc.).
    pub display_upper_datum: AltitudeDatum,
}

#[derive(Clone, Debug)]
enum MvtVal {
    Str(String),
    Num(f64),
    Bool(bool),
}

#[derive(Default)]
struct RawLayer<'a> {
    name: &'a str,
    extent: u32,
    keys: Vec<&'a str>,
    values: Vec<MvtVal>,
    features: Vec<&'a [u8]>,
}

/// Decodes `airspace` polygon features from an uncompressed Mapbox Vector Tile 2.1 buffer at `(zoom, tile_x, tile_y)`.
///
/// # Errors
///
/// Returns [`FlightDeckError::PmTiles`] on malformed protobuf varints or wire tags.
pub fn decode_mvt_airspace_tile(
    mvt_bytes: &[u8],
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) -> Result<Vec<AirspaceVolume>, FlightDeckError> {
    decode_mvt_airspace_features(mvt_bytes, zoom, tile_x, tile_y)
        .map(|items| items.into_iter().map(|item| item.volume).collect())
}

/// Decodes rich `airspace` features including `freqs`, `agency`, `hours`, and blanket status.
///
/// # Errors
///
/// Returns [`FlightDeckError::PmTiles`] on malformed protobuf varints or wire tags.
pub fn decode_mvt_airspace_features(
    mvt_bytes: &[u8],
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) -> Result<Vec<DecodedAirspaceFeature>, FlightDeckError> {
    let mut cursor = 0usize;
    let mut out = Vec::new();
    while cursor < mvt_bytes.len() {
        let tag = read_varint(mvt_bytes, &mut cursor)?;
        let field = tag >> 3;
        let wire = tag & 0x07;
        if field == 3 && wire == 2 {
            let slice = read_len_bytes(mvt_bytes, &mut cursor)?;
            let layer = decode_layer(slice)?;
            if layer.name == "airspace" {
                decode_layer_volumes(&layer, zoom, tile_x, tile_y, &mut out)?;
            }
        } else {
            skip_field(mvt_bytes, &mut cursor, wire)?;
        }
    }
    Ok(out)
}

fn decode_layer(bytes: &[u8]) -> PmResult<RawLayer<'_>> {
    let mut layer = RawLayer {
        extent: 4096,
        ..RawLayer::default()
    };
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        let tag = read_varint(bytes, &mut cursor)?;
        match (tag >> 3, tag & 0x07) {
            (1, 2) => {
                layer.name = core::str::from_utf8(read_len_bytes(bytes, &mut cursor)?).unwrap_or("")
            }
            (2, 2) => layer.features.push(read_len_bytes(bytes, &mut cursor)?),
            (3, 2) => layer
                .keys
                .push(core::str::from_utf8(read_len_bytes(bytes, &mut cursor)?).unwrap_or("")),
            (4, 2) => layer
                .values
                .push(decode_mvt_value(read_len_bytes(bytes, &mut cursor)?)?),
            (5, 0) => layer.extent = read_varint(bytes, &mut cursor)? as u32,
            (_, wire) => skip_field(bytes, &mut cursor, wire)?,
        }
    }
    Ok(layer)
}

fn decode_mvt_value(bytes: &[u8]) -> Result<MvtVal, FlightDeckError> {
    let mut cursor = 0usize;
    let mut result = MvtVal::Str(String::new());
    while cursor < bytes.len() {
        let tag = read_varint(bytes, &mut cursor)?;
        match (tag >> 3, tag & 0x07) {
            (1, 2) => {
                let s = read_len_bytes(bytes, &mut cursor)?;
                result = MvtVal::Str(core::str::from_utf8(s).unwrap_or("").to_owned());
            }
            (2, 5) => {
                let b = read_fixed(bytes, &mut cursor, 4)?;
                let arr = <[u8; 4]>::try_from(b).unwrap_or([0; 4]);
                result = MvtVal::Num(f64::from(f32::from_le_bytes(arr)));
            }
            (3, 1) => {
                let b = read_fixed(bytes, &mut cursor, 8)?;
                let arr = <[u8; 8]>::try_from(b).unwrap_or([0; 8]);
                result = MvtVal::Num(f64::from_le_bytes(arr));
            }
            (4 | 5, 0) => result = MvtVal::Num(read_varint(bytes, &mut cursor)? as f64),
            (6, 0) => {
                let raw = read_varint(bytes, &mut cursor)?;
                let signed = ((raw >> 1) as i64) ^ -((raw & 1) as i64);
                result = MvtVal::Num(signed as f64);
            }
            (7, 0) => {
                result = MvtVal::Bool(read_varint(bytes, &mut cursor)? != 0);
            }
            (_, wire) => skip_field(bytes, &mut cursor, wire)?,
        }
    }
    Ok(result)
}

fn decode_layer_volumes(
    layer: &RawLayer<'_>,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
    out: &mut Vec<DecodedAirspaceFeature>,
) -> Result<(), FlightDeckError> {
    for &feat_bytes in &layer.features {
        let mut cursor = 0usize;
        let mut geom_type = 0u64;
        let mut tags = Vec::new();
        let mut geom_cmds = Vec::new();
        while cursor < feat_bytes.len() {
            let tag = read_varint(feat_bytes, &mut cursor)?;
            match (tag >> 3, tag & 0x07) {
                (2, 2) => tags = read_packed_varints(read_len_bytes(feat_bytes, &mut cursor)?)?,
                (3, 0) => geom_type = read_varint(feat_bytes, &mut cursor)?,
                (4, 2) => {
                    geom_cmds = read_packed_varints(read_len_bytes(feat_bytes, &mut cursor)?)?;
                }
                (_, wire) => skip_field(feat_bytes, &mut cursor, wire)?,
            }
        }
        if geom_type != 3 {
            continue;
        }
        let polygons = decode_mvt_polygons(&geom_cmds, layer.extent.max(1), zoom, tile_x, tile_y);
        if polygons.is_empty() {
            continue;
        }
        if let Some(vol) = build_volume_from_tags(layer, &tags, (zoom, tile_x, tile_y), polygons) {
            out.push(vol);
        }
    }
    Ok(())
}

struct ParsedVolumeTags {
    airspace_key: String,
    ident: String,
    name: String,
    class_code: String,
    local_type: String,
    lower_ft: i32,
    upper_ft: i32,
    sector_upper_ft: Option<i32>,
    display_upper_ft: Option<i32>,
    lower_exclusive: bool,
    upper_exclusive: bool,
    lower_datum: AltitudeDatum,
    upper_datum: AltitudeDatum,
    display_upper_datum: AltitudeDatum,
    part: String,
    agency: Option<String>,
    hours: Option<String>,
    freqs_raw: String,
    notes: String,
    is_enroute_blanket: bool,
}

impl Default for ParsedVolumeTags {
    fn default() -> Self {
        Self {
            airspace_key: String::from("MVT-AIRSPACE"),
            ident: String::from("AIRSPACE"),
            name: String::from("AIRSPACE"),
            class_code: String::from("E"),
            local_type: String::from("CLASS_E5"),
            lower_ft: 0,
            upper_ft: 5_000,
            sector_upper_ft: None,
            display_upper_ft: None,
            lower_exclusive: false,
            upper_exclusive: false,
            lower_datum: AltitudeDatum::Msl,
            upper_datum: AltitudeDatum::Msl,
            display_upper_datum: AltitudeDatum::Msl,
            part: String::from("full"),
            agency: None,
            hours: None,
            freqs_raw: String::new(),
            notes: String::new(),
            is_enroute_blanket: false,
        }
    }
}

fn parse_volume_tag_kv(st: &mut ParsedVolumeTags, key: &str, val: &MvtVal) {
    match (key, val) {
        ("airspace_key", MvtVal::Str(s)) if !s.is_empty() => st.airspace_key.clone_from(s),
        ("ident", MvtVal::Str(s)) if !s.is_empty() => st.ident.clone_from(s),
        ("name", MvtVal::Str(s)) if !s.is_empty() => st.name.clone_from(s),
        ("class", MvtVal::Str(s)) => st.class_code.clone_from(s),
        ("local_type", MvtVal::Str(s)) => st.local_type.clone_from(s),
        ("part", MvtVal::Str(s)) if !s.is_empty() => st.part.clone_from(s),
        ("agency", MvtVal::Str(s)) if !s.is_empty() => st.agency = Some(s.clone()),
        ("hours", MvtVal::Str(s)) if !s.is_empty() => st.hours = Some(s.clone()),
        ("freqs", MvtVal::Str(s)) if !s.is_empty() => st.freqs_raw.clone_from(s),
        ("notes", MvtVal::Str(s)) if !s.is_empty() => st.notes.clone_from(s),
        ("is_enroute_blanket", MvtVal::Bool(b)) => st.is_enroute_blanket = *b,
        ("lower_ft", MvtVal::Num(n)) => st.lower_ft = n.round() as i32,
        ("upper_ft", MvtVal::Num(n)) => st.upper_ft = n.round() as i32,
        ("sector_upper_ft", MvtVal::Num(n)) => st.sector_upper_ft = Some(n.round() as i32),
        ("lower_exclusive", MvtVal::Bool(b)) => st.lower_exclusive = *b,
        ("upper_exclusive", MvtVal::Bool(b)) => st.upper_exclusive = *b,
        ("display_upper_m", MvtVal::Num(m)) if *m > 0.0 => {
            st.display_upper_ft = Some((m / 0.3048).round() as i32);
        }
        ("lower_datum", MvtVal::Str(s)) => st.lower_datum = parse_datum(s),
        ("upper_datum", MvtVal::Str(s)) => st.upper_datum = parse_datum(s),
        ("display_upper_datum", MvtVal::Str(s)) => {
            st.display_upper_datum = parse_datum(s);
            st.upper_datum = st.display_upper_datum;
        }
        _ => {}
    }
}

fn build_volume_from_tags(
    layer: &RawLayer<'_>,
    tags: &[u64],
    (zoom, tile_x, tile_y): (u8, u32, u32),
    polygons: Vec<AirspacePolygon>,
) -> Option<DecodedAirspaceFeature> {
    let mut st = ParsedVolumeTags::default();
    let mut idx = 0usize;
    while let (Some(&k_idx), Some(&v_idx)) = (tags.get(idx), tags.get(idx.saturating_add(1))) {
        idx = idx.saturating_add(2);
        if let (Some(&key), Some(val)) = (
            layer.keys.get(k_idx as usize),
            layer.values.get(v_idx as usize),
        ) {
            parse_volume_tag_kv(&mut st, key, val);
        }
    }
    let eff_upper_ft = st
        .display_upper_ft
        .or(st.sector_upper_ft)
        .unwrap_or(st.upper_ft)
        .max(st.lower_ft);
    let raw_airspace_key = st.airspace_key.clone();
    let part = st.part.clone();
    let sector_upper_ft = st.sector_upper_ft;
    let volume = AirspaceVolume {
        airspace_key: format!(
            "{}#{}@{}..{}@{zoom}/{tile_x}/{tile_y}",
            st.airspace_key, st.part, st.lower_ft, eff_upper_ft
        ),
        ident: st.ident,
        name: st.name,
        sector: Some(format!("mvt:{}:{zoom}:{tile_x}:{tile_y}", st.part)),
        classification: parse_classification(&st.class_code, &st.local_type),
        lower: VerticalLimit {
            datum: st.lower_datum,
            value_ft: st.lower_ft,
            exclusive: st.lower_exclusive,
        },
        upper: VerticalLimit {
            datum: st.upper_datum,
            value_ft: eff_upper_ft,
            exclusive: st.upper_exclusive,
        },
        hours_of_use: st.hours,
        controlling_agency: st.agency,
        polygons,
    };
    Some(DecodedAirspaceFeature {
        volume,
        raw_airspace_key,
        part,
        sector_upper_ft,
        freqs_raw: st.freqs_raw,
        notes: st.notes,
        is_enroute_blanket: st.is_enroute_blanket,
        display_upper_datum: st.display_upper_datum,
    })
}

fn decode_mvt_polygons(
    cmds: &[u64],
    extent: u32,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) -> Vec<AirspacePolygon> {
    let mut cx = 0i32;
    let mut cy = 0i32;
    let mut idx = 0usize;
    let mut current: Vec<(i32, i32)> = Vec::new();
    let mut polys: Vec<AirspacePolygon> = Vec::new();

    while let Some(&cmd_int) = cmds.get(idx) {
        idx = idx.saturating_add(1);
        let cmd_id = cmd_int & 0x07;
        let count = (cmd_int >> 3) as usize;
        match cmd_id {
            1 | 2 => {
                if cmd_id == 1 && current.len() >= 3 {
                    push_ring(&mut polys, &current, extent, zoom, tile_x, tile_y);
                    current.clear();
                }
                for _ in 0..count {
                    let Some(&dx_raw) = cmds.get(idx) else {
                        break;
                    };
                    let Some(&dy_raw) = cmds.get(idx.saturating_add(1)) else {
                        break;
                    };
                    idx = idx.saturating_add(2);
                    cx = cx.saturating_add(unzigzag32(dx_raw));
                    cy = cy.saturating_add(unzigzag32(dy_raw));
                    current.push((cx, cy));
                }
            }
            7 => {
                if current.len() >= 3 {
                    push_ring(&mut polys, &current, extent, zoom, tile_x, tile_y);
                }
                current.clear();
            }
            _ => break,
        }
    }
    polys
}

fn push_ring(
    polys: &mut Vec<AirspacePolygon>,
    ring: &[(i32, i32)],
    extent: u32,
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
) {
    let mut area2 = 0i64;
    for (i, &(x0, y0)) in ring.iter().enumerate() {
        let next = if i + 1 == ring.len() { 0 } else { i + 1 };
        if let Some(&(x1, y1)) = ring.get(next) {
            area2 += i64::from(x0) * i64::from(y1) - i64::from(x1) * i64::from(y0);
        }
    }
    let geo: Vec<GeodeticPosition> = ring
        .iter()
        .map(|&(px, py)| tile_px_to_geodetic(zoom, tile_x, tile_y, px, py, extent))
        .collect();
    if geo.len() < 3 {
        return;
    }
    if area2 >= 0 || polys.is_empty() {
        polys.push(AirspacePolygon {
            exterior: geo,
            interiors: Vec::new(),
        });
    } else if let Some(last) = polys.last_mut() {
        last.interiors.push(geo);
    }
}

fn tile_px_to_geodetic(
    zoom: u8,
    tile_x: u32,
    tile_y: u32,
    px: i32,
    py: i32,
    extent: u32,
) -> GeodeticPosition {
    let n = f64::from(1u32 << zoom.min(24));
    let u = (f64::from(tile_x) + f64::from(px) / f64::from(extent)) / n;
    let v = (f64::from(tile_y) + f64::from(py) / f64::from(extent)) / n;
    let lon_deg = (u * 360.0 - 180.0).clamp(-180.0, 180.0);
    let lat_rad = libm::atan(libm::sinh(PI * (1.0 - 2.0 * v)));
    let lat_deg = lat_rad.to_degrees().clamp(-85.051_129, 85.051_129);
    GeodeticPosition::wgs84(lat_deg, lon_deg, 0.0)
}

fn parse_datum(s: &str) -> AltitudeDatum {
    match s {
        "sfc" => AltitudeDatum::Surface,
        "agl" => AltitudeDatum::Agl,
        "fl" => AltitudeDatum::FlightLevel,
        "unl" => AltitudeDatum::Unlimited,
        _ => AltitudeDatum::Msl,
    }
}

fn parse_classification(class_code: &str, local_type: &str) -> AirspaceClassification {
    let controlled = |class, lt| AirspaceClassification::Controlled {
        class,
        local_type: lt,
    };
    match class_code {
        "B" => controlled(ControlledAirspaceClass::ClassB, ControlledLocalType::ClassB),
        "C" => controlled(ControlledAirspaceClass::ClassC, ControlledLocalType::ClassC),
        "D" => controlled(ControlledAirspaceClass::ClassD, ControlledLocalType::ClassD),
        "P" => AirspaceClassification::SpecialUse(SuaKind::Prohibited),
        "R" => AirspaceClassification::SpecialUse(SuaKind::Restricted),
        "W" => AirspaceClassification::SpecialUse(SuaKind::Warning),
        "MOA" => AirspaceClassification::SpecialUse(SuaKind::Moa),
        "A" => AirspaceClassification::SpecialUse(SuaKind::Alert),
        _ => {
            let lt = match local_type {
                "CLASS_E2" => ControlledLocalType::ClassE2Surface,
                "CLASS_E3" => ControlledLocalType::ClassE3Extension,
                "CLASS_E4" => ControlledLocalType::ClassE4Extension,
                "CLASS_E5" => ControlledLocalType::ClassE5Transition,
                "CLASS_E6" => ControlledLocalType::ClassE6Enroute,
                _ => ControlledLocalType::ClassEOther,
            };
            controlled(ControlledAirspaceClass::ClassE, lt)
        }
    }
}

fn unzigzag32(v: u64) -> i32 {
    let v32 = v as u32;
    ((v32 >> 1) as i32) ^ -((v32 & 1) as i32)
}

#[cfg(test)]
mod tests;
