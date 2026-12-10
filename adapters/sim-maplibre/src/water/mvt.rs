//! Pure-Rust Mapbox Vector Tile (MVT v2.1) decoder extracting OpenMapTiles `water`
//! polygons and `transportation` / `aeroway` bridge exclusion spans.

mod bridges;

pub(crate) use bridges::MvtBridgeSegment;

/// Combined decoded OSM water polygons and bridge spans from a single MVT tile.
#[derive(Clone, Debug, Default)]
pub(crate) struct DecodedMvtWater {
    pub(crate) polygons: Vec<WaterPolygon>,
    pub(crate) bridges: Vec<MvtBridgeSegment>,
}

/// One decoded OSM water polygon in tile local coordinates (`[0, extent]^2`, `+Y` down).
#[derive(Clone, Debug)]
pub(crate) struct WaterPolygon {
    pub(crate) exterior: Vec<[f64; 2]>,
    pub(crate) holes: Vec<Vec<[f64; 2]>>,
    pub(crate) extent: f64,
}

#[derive(Clone, Debug)]
pub(super) enum TagVal {
    Str(String),
    Int(i64),
    Bool(bool),
    Other,
}

pub(super) struct WireCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireCursor<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    pub(super) fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    pub(super) fn read_varint(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        let mut shift = 0_u32;
        loop {
            let b = *self.bytes.get(self.pos)?;
            self.pos = self.pos.wrapping_add(1);
            value |= u64::from(b & 0x7f).checked_shl(shift)?;
            if (b & 0x80) == 0 {
                return Some(value);
            }
            shift = shift.wrapping_add(7);
            if shift >= 64 {
                return None;
            }
        }
    }

    pub(super) fn read_slice(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let slice = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    pub(super) fn skip_field(&mut self, wire_type: u64) -> Option<()> {
        match wire_type {
            0 => {
                let _ = self.read_varint()?;
                Some(())
            }
            1 => self.read_slice(8).map(|_| ()),
            2 => {
                let len = usize::try_from(self.read_varint()?).ok()?;
                self.read_slice(len).map(|_| ())
            }
            5 => self.read_slice(4).map(|_| ()),
            _ => None,
        }
    }
}

pub(super) struct MvtLayerParts<'a> {
    pub(super) extent: f64,
    pub(super) keys: Vec<String>,
    pub(super) values: Vec<TagVal>,
    pub(super) feature_slices: Vec<&'a [u8]>,
}

pub(super) struct MvtFeatureParts<'a> {
    pub(super) tags_bytes: &'a [u8],
    pub(super) geom_type: u64,
    pub(super) geom_bytes: &'a [u8],
}

/// Decodes OSM `"water"` polygons and `"transportation"`/`"aeroway"` bridge spans from MVT bytes.
pub(crate) fn decode_mvt_water_tile(mvt_bytes: &[u8]) -> DecodedMvtWater {
    let mut cursor = WireCursor::new(mvt_bytes);
    let mut out = DecodedMvtWater::default();
    while !cursor.is_eof() {
        let Some(tag) = cursor.read_varint() else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 7;
        if field_num == 3 && wire_type == 2 {
            let Some(len) = cursor.read_varint().and_then(|v| usize::try_from(v).ok()) else {
                break;
            };
            let Some(layer_bytes) = cursor.read_slice(len) else {
                break;
            };
            match read_layer_name(layer_bytes) {
                Some(b"water") => decode_water_layer(layer_bytes, &mut out.polygons),
                Some(b"transportation") => {
                    bridges::decode_bridge_layer(layer_bytes, false, &mut out.bridges);
                }
                Some(b"aeroway") => {
                    bridges::decode_bridge_layer(layer_bytes, true, &mut out.bridges);
                }
                _ => {}
            }
        } else if cursor.skip_field(wire_type).is_none() {
            break;
        }
    }
    out
}

/// Decodes all permanent OSM `"water"` polygon features from raw MVT protobuf bytes.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn decode_mvt_water_polygons(mvt_bytes: &[u8]) -> Vec<WaterPolygon> {
    decode_mvt_water_tile(mvt_bytes).polygons
}

fn read_layer_name(layer_bytes: &[u8]) -> Option<&[u8]> {
    let mut cursor = WireCursor::new(layer_bytes);
    while !cursor.is_eof() {
        let tag = cursor.read_varint()?;
        let field_num = tag >> 3;
        let wire_type = tag & 7;
        if field_num == 1 && wire_type == 2 {
            let len = usize::try_from(cursor.read_varint()?).ok()?;
            return cursor.read_slice(len);
        }
        cursor.skip_field(wire_type)?;
    }
    None
}

fn decode_water_layer(layer_bytes: &[u8], out: &mut Vec<WaterPolygon>) {
    let parts = read_layer_parts(layer_bytes);
    for feat in parts.feature_slices {
        decode_water_feature(feat, parts.extent, &parts.keys, &parts.values, out);
    }
}

pub(super) fn read_layer_parts(layer_bytes: &[u8]) -> MvtLayerParts<'_> {
    let mut cursor = WireCursor::new(layer_bytes);
    let mut extent = 4096.0_f64;
    let mut keys: Vec<String> = Vec::new();
    let mut values: Vec<TagVal> = Vec::new();
    let mut feature_slices: Vec<&[u8]> = Vec::new();

    while !cursor.is_eof() {
        let Some(tag) = cursor.read_varint() else {
            break;
        };
        match (tag >> 3, tag & 7) {
            (2, 2) => {
                let Some(slice) = read_bytes_field(&mut cursor) else {
                    break;
                };
                feature_slices.push(slice);
            }
            (3, 2) => {
                let Some(slice) = read_bytes_field(&mut cursor) else {
                    break;
                };
                keys.push(String::from_utf8_lossy(slice).into_owned());
            }
            (4, 2) => {
                let Some(slice) = read_bytes_field(&mut cursor) else {
                    break;
                };
                values.push(decode_mvt_value(slice));
            }
            (5, 0) => {
                if let Some(v) = cursor.read_varint() {
                    extent = (v as f64).max(1.0);
                }
            }
            (_, wt) => {
                if cursor.skip_field(wt).is_none() {
                    break;
                }
            }
        }
    }

    MvtLayerParts {
        extent,
        keys,
        values,
        feature_slices,
    }
}

fn read_bytes_field<'a>(cursor: &mut WireCursor<'a>) -> Option<&'a [u8]> {
    let len = usize::try_from(cursor.read_varint()?).ok()?;
    cursor.read_slice(len)
}

fn decode_mvt_value(bytes: &[u8]) -> TagVal {
    let mut cursor = WireCursor::new(bytes);
    let mut out = TagVal::Other;
    while !cursor.is_eof() {
        let Some(tag) = cursor.read_varint() else {
            break;
        };
        match (tag >> 3, tag & 7) {
            (1, 2) => {
                let Some(slice) = read_bytes_field(&mut cursor) else {
                    break;
                };
                out = TagVal::Str(String::from_utf8_lossy(slice).into_owned());
            }
            (4, 0) => {
                if let Some(v) = cursor.read_varint() {
                    out = TagVal::Int(i64::try_from(v).unwrap_or(i64::MAX));
                }
            }
            (5, 0) => {
                if let Some(v) = cursor.read_varint() {
                    out = TagVal::Int(i64::try_from(v).unwrap_or(i64::MAX));
                }
            }
            (6, 0) => {
                if let Some(v) = cursor.read_varint() {
                    out = TagVal::Int(zigzag_i64(v));
                }
            }
            (7, 0) => {
                if let Some(v) = cursor.read_varint() {
                    out = TagVal::Bool(v != 0);
                }
            }
            (_, wt) => {
                if cursor.skip_field(wt).is_none() {
                    break;
                }
            }
        }
    }
    out
}

pub(super) fn read_feature_parts(bytes: &[u8]) -> Option<MvtFeatureParts<'_>> {
    let mut cursor = WireCursor::new(bytes);
    let mut tags_bytes: &[u8] = &[];
    let mut geom_bytes: &[u8] = &[];
    let mut geom_type: u64 = 0;

    while !cursor.is_eof() {
        let Some(tag) = cursor.read_varint() else {
            break;
        };
        match (tag >> 3, tag & 7) {
            (2, 2) => tags_bytes = read_bytes_field(&mut cursor)?,
            (3, 0) => geom_type = cursor.read_varint()?,
            (4, 2) => geom_bytes = read_bytes_field(&mut cursor)?,
            (_, wt) => cursor.skip_field(wt)?,
        }
    }
    Some(MvtFeatureParts {
        tags_bytes,
        geom_type,
        geom_bytes,
    })
}

fn decode_water_feature(
    bytes: &[u8],
    extent: f64,
    keys: &[String],
    values: &[TagVal],
    out: &mut Vec<WaterPolygon>,
) {
    let Some(feat) = read_feature_parts(bytes) else {
        return;
    };

    // MVT GeomType::POLYGON == 3
    if feat.geom_type != 3
        || feat.geom_bytes.is_empty()
        || !keep_water_feature(feat.tags_bytes, keys, values)
    {
        return;
    }
    let rings = decode_polygon_rings(feat.geom_bytes);
    group_rings_into_polygons(rings, extent, out);
}

fn keep_water_feature(tags_bytes: &[u8], keys: &[String], values: &[TagVal]) -> bool {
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
            ("intermittent", TagVal::Int(1) | TagVal::Bool(true)) => return false,
            ("class", TagVal::Str(c)) if c == "swimming_pool" => return false,
            _ => {}
        }
    }
    true
}

pub(super) fn decode_polygon_rings(geom_bytes: &[u8]) -> Vec<Vec<[f64; 2]>> {
    let mut cursor = WireCursor::new(geom_bytes);
    let mut rings = Vec::new();
    let mut current: Vec<[f64; 2]> = Vec::new();
    let mut cx = 0_i64;
    let mut cy = 0_i64;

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
                        return rings;
                    };
                    if i == 0 && !current.is_empty() {
                        rings.push(std::mem::take(&mut current));
                    }
                    cx = cx.wrapping_add(zigzag_i64(dx));
                    cy = cy.wrapping_add(zigzag_i64(dy));
                    current.push([cx as f64, cy as f64]);
                }
            }
            2 => {
                for _ in 0..count {
                    let (Some(dx), Some(dy)) = (cursor.read_varint(), cursor.read_varint()) else {
                        return rings;
                    };
                    cx = cx.wrapping_add(zigzag_i64(dx));
                    cy = cy.wrapping_add(zigzag_i64(dy));
                    current.push([cx as f64, cy as f64]);
                }
            }
            7 => {
                if current.len() >= 3 {
                    rings.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
            _ => return rings,
        }
    }
    if current.len() >= 3 {
        rings.push(current);
    }
    rings
}

fn group_rings_into_polygons(rings: Vec<Vec<[f64; 2]>>, extent: f64, out: &mut Vec<WaterPolygon>) {
    let mut current: Option<WaterPolygon> = None;
    for mut ring in rings {
        if ring.len() >= 2 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() < 3 {
            continue;
        }
        let area = signed_area(&ring);
        if area.abs() < 1e-3 {
            continue;
        }
        // MVT v2.1: positive shoelace area in +Y-down coords is CW = exterior ring; negative = hole.
        if area > 0.0 {
            if let Some(poly) = current.take() {
                out.push(poly);
            }
            current = Some(WaterPolygon {
                exterior: ring,
                holes: Vec::new(),
                extent,
            });
        } else if let Some(poly) = current.as_mut() {
            poly.holes.push(ring);
        }
    }
    if let Some(poly) = current {
        out.push(poly);
    }
}

pub(crate) fn signed_area(ring: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0_f64;
    let n = ring.len();
    for i in 0..n {
        let j = (i.wrapping_add(1)) % n;
        if let (Some(a), Some(b)) = (ring.get(i), ring.get(j)) {
            sum += a[0] * b[1] - b[0] * a[1];
        }
    }
    0.5 * sum
}

pub(super) fn zigzag_i64(n: u64) -> i64 {
    ((n >> 1) as i64) ^ (-((n & 1) as i64))
}
