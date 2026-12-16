//! Binary wire-reading primitives shared by `PMTiles` v3 headers, directories, and MVT streams.

use flightdeck_link::error::FlightDeckError;

const PMTILES_V3_MAGIC: &[u8; 8] = b"PMTiles\x03";
const PMTILES_HEADER_BYTES: usize = 127;

/// Parsed 127-byte `PMTiles` v3 archive header (`Flightbag` `airspace.pmtiles`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PmTilesHeader {
    /// Byte offset of the root directory.
    pub root_dir_offset: u64,
    /// Byte length of the root directory.
    pub root_dir_bytes: u64,
    /// Byte offset of the JSON metadata block.
    pub metadata_offset: u64,
    /// Byte length of the JSON metadata block.
    pub metadata_bytes: u64,
    /// Byte offset of leaf directory blocks.
    pub leaf_dirs_offset: u64,
    /// Byte length of leaf directory blocks.
    pub leaf_dirs_bytes: u64,
    /// Byte offset of tile data payloads.
    pub tile_data_offset: u64,
    /// Byte length of tile data payloads.
    pub tile_data_bytes: u64,
    /// Number of addressed tiles in the archive.
    pub addressed_tiles_count: u64,
    /// Internal directory/metadata compression (`1` = None, `2` = Gzip).
    pub internal_compression: u8,
    /// Tile payload compression (`1` = None, `2` = Gzip).
    pub tile_compression: u8,
    /// Tile payload type (`1` = MVT).
    pub tile_type: u8,
    /// Minimum zoom level.
    pub min_zoom: u8,
    /// Maximum zoom level.
    pub max_zoom: u8,
    /// Geographic bounds `[min_lon, min_lat, max_lon, max_lat]` in degrees.
    pub bounds_deg: [f64; 4],
}

/// Parses and validates a 127-byte `PMTiles` v3 header prefix.
///
/// # Errors
///
/// Returns [`FlightDeckError::PmTiles`] if `bytes` is shorter than 127 bytes or lacks `PMTiles\x03`.
pub fn parse_pmtiles_header(bytes: &[u8]) -> Result<PmTilesHeader, FlightDeckError> {
    if bytes.len() < PMTILES_HEADER_BYTES {
        return Err(pm_err(format!(
            "header shorter than 127 bytes ({})",
            bytes.len()
        )));
    }
    if bytes.get(0..8) != Some(PMTILES_V3_MAGIC) {
        return Err(pm_err("invalid PMTiles v3 magic"));
    }
    let min_lon = f64::from(i32_le(bytes, 102)?) * 1e-7;
    let min_lat = f64::from(i32_le(bytes, 106)?) * 1e-7;
    let max_lon = f64::from(i32_le(bytes, 110)?) * 1e-7;
    let max_lat = f64::from(i32_le(bytes, 114)?) * 1e-7;
    Ok(PmTilesHeader {
        root_dir_offset: u64_le(bytes, 8)?,
        root_dir_bytes: u64_le(bytes, 16)?,
        metadata_offset: u64_le(bytes, 24)?,
        metadata_bytes: u64_le(bytes, 32)?,
        leaf_dirs_offset: u64_le(bytes, 40)?,
        leaf_dirs_bytes: u64_le(bytes, 48)?,
        tile_data_offset: u64_le(bytes, 56)?,
        tile_data_bytes: u64_le(bytes, 64)?,
        addressed_tiles_count: u64_le(bytes, 72)?,
        internal_compression: *bytes.get(97).unwrap_or(&0),
        tile_compression: *bytes.get(98).unwrap_or(&0),
        tile_type: *bytes.get(99).unwrap_or(&0),
        min_zoom: *bytes.get(100).unwrap_or(&0),
        max_zoom: *bytes.get(101).unwrap_or(&0),
        bounds_deg: [min_lon, min_lat, max_lon, max_lat],
    })
}

pub(crate) type PmResult<T> = Result<T, FlightDeckError>;

pub(crate) fn pm_err(reason: impl Into<String>) -> FlightDeckError {
    FlightDeckError::PmTiles {
        reason: reason.into(),
    }
}

pub(crate) fn read_varint(bytes: &[u8], cursor: &mut usize) -> PmResult<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    loop {
        let b = *bytes
            .get(*cursor)
            .ok_or_else(|| pm_err("unexpected EOF in varint"))?;
        *cursor = cursor.saturating_add(1);
        val |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift = shift.saturating_add(7);
        if shift >= 64 {
            return Err(pm_err("varint overflow"));
        }
    }
}

pub(crate) fn read_len_bytes<'a>(bytes: &'a [u8], cursor: &mut usize) -> PmResult<&'a [u8]> {
    let len = read_varint(bytes, cursor)? as usize;
    read_fixed(bytes, cursor, len)
}

pub(crate) fn read_fixed<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    len: usize,
) -> PmResult<&'a [u8]> {
    let end = cursor.saturating_add(len);
    let slice = bytes
        .get(*cursor..end)
        .ok_or_else(|| pm_err("field exceeds buffer"))?;
    *cursor = end;
    Ok(slice)
}

pub(crate) fn read_packed_varints(bytes: &[u8]) -> PmResult<Vec<u64>> {
    let mut cursor = 0usize;
    let mut out = Vec::new();
    while cursor < bytes.len() {
        out.push(read_varint(bytes, &mut cursor)?);
    }
    Ok(out)
}

pub(crate) fn skip_field(bytes: &[u8], cursor: &mut usize, wire: u64) -> PmResult<()> {
    match wire {
        0 => read_varint(bytes, cursor).map(|_| ()),
        1 => read_fixed(bytes, cursor, 8).map(|_| ()),
        2 => read_len_bytes(bytes, cursor).map(|_| ()),
        5 => read_fixed(bytes, cursor, 4).map(|_| ()),
        other => Err(pm_err(format!("unsupported wire type {other}"))),
    }
}

pub(crate) fn u64_le(bytes: &[u8], offset: usize) -> PmResult<u64> {
    let mut c = offset;
    let arr = <[u8; 8]>::try_from(read_fixed(bytes, &mut c, 8)?).unwrap_or([0; 8]);
    Ok(u64::from_le_bytes(arr))
}

pub(crate) fn i32_le(bytes: &[u8], offset: usize) -> PmResult<i32> {
    let mut c = offset;
    let arr = <[u8; 4]>::try_from(read_fixed(bytes, &mut c, 4)?).unwrap_or([0; 4]);
    Ok(i32::from_le_bytes(arr))
}
