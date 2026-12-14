//! Text and Weather Graphical Overlay (TWGO) decoder for FIS-B Products 8, 11, 12, 14, and 15.

use super::dlac::decode_dlac_text;

/// Altitude datum for a decoded TWGO graphical advisory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FisBAltitudeDatum {
    /// Height above mean sea level (`feet`).
    MeanSeaLevel,
    /// Height above ground level (`feet`).
    AboveGroundLevel,
}

/// Decoded graphical weather/airspace advisory record from TWGO Products 11, 12, 14, or 15.
#[derive(Clone, Debug, PartialEq)]
pub struct FisBGraphicalAdvisory {
    /// Stable advisory ID (`fisb-<pid>-<yy>-<num>`).
    pub advisory_id: String,
    /// FIS-B product ID (`11`, `12`, `14`, `15`).
    pub product_id: u16,
    /// Whether the advisory was cancelled (`object_status == 13`).
    pub cancelled: bool,
    /// Polygon (`true`) vs polyline (`false`).
    pub is_polygon: bool,
    /// Vertices as `(latitude_deg, longitude_deg)`.
    pub positions: Vec<(f64, f64)>,
    /// Altitude datum (`MSL` or `AGL`).
    pub datum: FisBAltitudeDatum,
    /// Minimum vertex altitude in feet.
    pub base_ft: u32,
    /// Maximum vertex altitude in feet.
    pub top_ft: u32,
    /// Start validity `(month, day, hour, minute)` if present.
    pub start_mdhm: (u8, u8, u8, u8),
    /// End validity `(month, day, hour, minute)` if present.
    pub end_mdhm: (u8, u8, u8, u8),
}

/// Decoded record from a TWGO product payload (`8`, `11`, `12`, `14`, `15`).
#[derive(Clone, Debug, PartialEq)]
pub enum TwgoDecodedItem {
    /// Graphical polygon/polyline advisory.
    Graphical(FisBGraphicalAdvisory),
    /// Textual advisory or NOTAM record.
    Text {
        /// Product ID (`8`, `11`, `12`, `14`, `15`).
        product_id: u16,
        /// Advisory or report identifier.
        report_id: String,
        /// Decoded DLAC text.
        text: String,
    },
}

/// Decodes a complete TWGO payload (`product_id` in `8, 11, 12, 14, 15`).
#[must_use]
pub fn decode_twgo_product(product_id: u16, payload: &[u8]) -> Vec<TwgoDecodedItem> {
    let Some(header) = payload.get(..6) else {
        return Vec::new();
    };
    let report_year = header.get(1).copied().unwrap_or(0) & 0x7f;
    let rec_count = usize::from(header.get(5).copied().unwrap_or(0) & 0x0f);
    if rec_count == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut offset = 6_usize;
    for _ in 0..rec_count {
        let Some(rec_hdr) = payload.get(offset..offset.saturating_add(3)) else {
            break;
        };
        let rec_len = (usize::from(rec_hdr.first().copied().unwrap_or(0)) << 8)
            | usize::from(rec_hdr.get(1).copied().unwrap_or(0));
        let rec_format = rec_hdr.get(2).copied().unwrap_or(0) >> 4;
        let rec_start = offset.saturating_add(3);
        let rec_end = rec_start.saturating_add(rec_len);
        let Some(rec_bytes) = payload.get(rec_start..rec_end) else {
            break;
        };
        offset = rec_end;
        match rec_format {
            2 => {
                if let Some(txt) = decode_text_record(product_id, report_year, rec_bytes) {
                    out.push(txt);
                }
            }
            8 => {
                if let Some(gfx) = decode_graphical_record(product_id, report_year, rec_bytes) {
                    out.push(TwgoDecodedItem::Graphical(gfx));
                }
            }
            _ => {}
        }
    }
    out
}

fn decode_text_record(product_id: u16, report_year: u8, rec: &[u8]) -> Option<TwgoDecodedItem> {
    // 5-byte record metadata prefix: report_number (14 bits) + ... then DLAC text.
    if rec.len() < 5 {
        return None;
    }
    let report_num = (u16::from(rec.first().copied().unwrap_or(0) & 0x3f) << 8)
        | u16::from(rec.get(1).copied().unwrap_or(0));
    let dlac_bytes = rec.get(5..)?;
    let text = decode_dlac_text(dlac_bytes)
        .trim_matches(['\x03', '\x1e', ' '])
        .to_owned();
    if text.is_empty() {
        return None;
    }
    Some(TwgoDecodedItem::Text {
        product_id,
        report_id: format!("fisb-{product_id}-{report_year:02}-{report_num}"),
        text,
    })
}

fn decode_graphical_record(
    product_id: u16,
    report_year: u8,
    rec: &[u8],
) -> Option<FisBGraphicalAdvisory> {
    let fixed = rec.get(..5)?;
    let report_num = (u16::from(fixed.first().copied().unwrap_or(0) & 0x3f) << 8)
        | u16::from(fixed.get(1).copied().unwrap_or(0));
    let label_flag = (fixed.get(4).copied().unwrap_or(0) & 1) != 0;
    let obj_off = 5_usize.saturating_add(if label_flag { 9 } else { 2 });
    let object = rec.get(obj_off..obj_off.saturating_add(2))?;
    let qualifier_bytes = if (object.first().copied().unwrap_or(0) & 0x40) != 0 {
        3_usize
    } else {
        0_usize
    };
    let status = object.get(1).copied().unwrap_or(0) & 0x0f;
    let timing_off = obj_off.saturating_add(2).saturating_add(qualifier_bytes);
    let timing = rec.get(timing_off..timing_off.saturating_add(2))?;
    let geom_opt = timing.first().copied().unwrap_or(0) & 0x0f;
    if !matches!(geom_opt, 3 | 4 | 11 | 12) {
        return None;
    }
    let vertex_count = usize::from(timing.get(1).copied().unwrap_or(0) & 0x3f).saturating_add(1);
    let val_off = timing_off.saturating_add(2);
    let val_bytes = rec.get(val_off..val_off.saturating_add(8))?;
    let start_mdhm = (
        val_bytes.first().copied().unwrap_or(1),
        val_bytes.get(1).copied().unwrap_or(1),
        val_bytes.get(2).copied().unwrap_or(0),
        val_bytes.get(3).copied().unwrap_or(0),
    );
    let end_mdhm = (
        val_bytes.get(4).copied().unwrap_or(1),
        val_bytes.get(5).copied().unwrap_or(1),
        val_bytes.get(6).copied().unwrap_or(0),
        val_bytes.get(7).copied().unwrap_or(0),
    );
    let v_off = val_off.saturating_add(8);
    let v_bytes = rec.get(v_off..v_off.saturating_add(vertex_count.saturating_mul(6)))?;
    let (positions, base_ft, top_ft) = parse_vertices(v_bytes)?;
    let datum = if matches!(geom_opt, 4 | 12) {
        FisBAltitudeDatum::AboveGroundLevel
    } else {
        FisBAltitudeDatum::MeanSeaLevel
    };
    Some(FisBGraphicalAdvisory {
        advisory_id: format!("fisb-{product_id}-{report_year:02}-{report_num}"),
        product_id,
        cancelled: status == 13,
        is_polygon: matches!(geom_opt, 3 | 4),
        positions,
        datum,
        base_ft,
        top_ft,
        start_mdhm,
        end_mdhm,
    })
}

#[allow(clippy::type_complexity)]
fn parse_vertices(v_bytes: &[u8]) -> Option<(Vec<(f64, f64)>, u32, u32)> {
    if v_bytes.is_empty() || !v_bytes.len().is_multiple_of(6) {
        return None;
    }
    let mut positions = Vec::with_capacity(v_bytes.len() / 6);
    let mut base_ft = u32::MAX;
    let mut top_ft = 0_u32;
    let (chunks, _) = v_bytes.as_chunks::<6>();
    for chunk in chunks {
        let encoded = chunk
            .iter()
            .fold(0_u64, |acc, &b| (acc << 8) | u64::from(b));
        let lon_raw = ((encoded >> 29) & 0x7_ffff) as u32;
        let lat_raw = ((encoded >> 10) & 0x7_ffff) as u32;
        let alt_ft = ((encoded & 0x3ff) as u32).saturating_mul(100);
        positions.push((angular_deg(lat_raw), angular_deg(lon_raw)));
        base_ft = base_ft.min(alt_ft);
        top_ft = top_ft.max(alt_ft);
    }
    if positions.is_empty() {
        return None;
    }
    Some((positions, base_ft, top_ft))
}

fn angular_deg(encoded: u32) -> f64 {
    let signed = if (encoded & 0x4_0000) == 0 {
        i64::from(encoded)
    } else {
        i64::from(encoded) - 0x8_0000
    };
    (signed as f64) * 360.0 / 524_288.0
}
