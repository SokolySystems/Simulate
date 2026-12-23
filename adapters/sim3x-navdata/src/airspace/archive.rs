//! Reads one level of a PMTiles archive held in memory.

use std::io::Read;

use flate2::read::GzDecoder;
use flightdeck_map::airspace::pmtiles::{PmTilesHeader, parse_pmtiles_header};

use crate::error::NavDataError;

const GZIP: u8 = 2;
/// Leaf directories are one level deep in practice. A damaged archive could point back at
/// itself.
const DEEPEST_DIRECTORY: u8 = 4;
/// No directory or tile of an airspace archive is near this large, bytes.
const MOST_UNPACKED: u64 = 64 << 20;

/// A tile, unpacked.
pub(super) struct Tile {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) payload: Vec<u8>,
}

/// An entry of a directory: a run of tiles that share a payload, or another directory.
#[derive(Clone, Copy)]
struct Entry {
    first_tile: u64,
    run: u64,
    offset: u64,
    length: u64,
}

pub(super) struct Archive<'a> {
    bytes: &'a [u8],
    header: PmTilesHeader,
}

impl<'a> Archive<'a> {
    pub(super) fn open(bytes: &'a [u8]) -> Result<Self, NavDataError> {
        let header =
            parse_pmtiles_header(bytes).map_err(|error| damaged(format!("header: {error}")))?;
        Ok(Self { bytes, header })
    }

    /// Every tile of the level `zoom`.
    pub(super) fn tiles(&self, zoom: u8) -> Result<Vec<Tile>, NavDataError> {
        if !(self.header.min_zoom..=self.header.max_zoom).contains(&zoom) {
            return Err(damaged(format!(
                "no level {zoom}, only {} to {}",
                self.header.min_zoom, self.header.max_zoom
            )));
        }
        let first = ((1_u64 << (2 * u32::from(zoom))) - 1) / 3;
        let end = ((1_u64 << (2 * (u32::from(zoom) + 1))) - 1) / 3;
        let mut entries = Vec::new();
        let (offset, length) = (self.header.root_dir_offset, self.header.root_dir_bytes);
        self.walk(offset, length, first..end, 0, &mut entries)?;
        let mut tiles = Vec::new();
        for entry in entries {
            let offset = self.header.tile_data_offset.saturating_add(entry.offset);
            let packed = self.range(offset, entry.length)?;
            let payload = unpack(packed, self.header.tile_compression)?;
            let last = entry.first_tile.saturating_add(entry.run).min(end);
            for number in entry.first_tile.max(first)..last {
                let [x, y] = place(zoom, number - first);
                tiles.push(Tile {
                    x,
                    y,
                    payload: payload.clone(),
                });
            }
        }
        Ok(tiles)
    }

    /// The cycle the archive's description names, `AIRAC 2612`, or nothing.
    pub(super) fn cycle(&self) -> Result<String, NavDataError> {
        let packed = self.range(self.header.metadata_offset, self.header.metadata_bytes)?;
        if packed.is_empty() {
            return Ok(String::new());
        }
        let metadata = unpack(packed, self.header.internal_compression)?;
        let metadata: serde_json::Value = serde_json::from_slice(&metadata)
            .map_err(|error| damaged(format!("metadata: {error}")))?;
        let name = metadata.get("name").and_then(serde_json::Value::as_str);
        let code = name
            .and_then(|name| name.split_once("AIRAC "))
            .and_then(|(_, code)| code.get(..4));
        Ok(code.unwrap_or_default().to_owned())
    }

    /// Collects the entries of a directory, and of those under it, that have tiles in
    /// `wanted`.
    fn walk(
        &self,
        offset: u64,
        length: u64,
        wanted: std::ops::Range<u64>,
        depth: u8,
        found: &mut Vec<Entry>,
    ) -> Result<(), NavDataError> {
        if depth > DEEPEST_DIRECTORY {
            return Err(damaged("directories nested too deep".to_owned()));
        }
        let packed = self.range(offset, length)?;
        let directory = unpack(packed, self.header.internal_compression)?;
        let entries = entries(&directory)
            .ok_or_else(|| damaged(format!("the directory at byte {offset} is cut short")))?;
        for (at, entry) in entries.iter().enumerate() {
            let next = entries.get(at.wrapping_add(1));
            let end = match entry.run {
                0 => next.map_or(u64::MAX, |next| next.first_tile),
                run => entry.first_tile.saturating_add(run),
            };
            if entry.first_tile >= wanted.end || end <= wanted.start {
                continue;
            }
            if entry.run > 0 {
                found.push(*entry);
            } else {
                let leaf = self.header.leaf_dirs_offset.saturating_add(entry.offset);
                self.walk(leaf, entry.length, wanted.clone(), depth + 1, found)?;
            }
        }
        Ok(())
    }

    fn range(&self, offset: u64, length: u64) -> Result<&'a [u8], NavDataError> {
        let slice = || {
            let start = usize::try_from(offset).ok()?;
            let end = start.checked_add(usize::try_from(length).ok()?)?;
            self.bytes.get(start..end)
        };
        slice().ok_or_else(|| {
            damaged(format!(
                "{length} bytes at {offset} run past its {} bytes",
                self.bytes.len()
            ))
        })
    }
}

fn damaged(detail: String) -> NavDataError {
    NavDataError::Airspace { detail }
}

fn unpack(packed: &[u8], compression: u8) -> Result<Vec<u8>, NavDataError> {
    if compression != GZIP {
        return Ok(packed.to_vec());
    }
    let mut unpacked = Vec::new();
    GzDecoder::new(packed)
        .take(MOST_UNPACKED)
        .read_to_end(&mut unpacked)
        .map_err(|error| damaged(format!("unpacking {} bytes: {error}", packed.len())))?;
    Ok(unpacked)
}

/// A directory is four columns of variable-length numbers: the step to each entry's first
/// tile, its run, its length and its offset.
fn entries(directory: &[u8]) -> Option<Vec<Entry>> {
    let mut rest = directory;
    let count = usize::try_from(number(&mut rest)?).ok()?;
    // Every entry takes four bytes or more, so a longer count is damage.
    if count > directory.len() / 4 {
        return None;
    }
    let mut column = || {
        (0..count)
            .map(|_| number(&mut rest))
            .collect::<Option<Vec<u64>>>()
    };
    let (steps, runs, lengths, offsets) = (column()?, column()?, column()?, column()?);
    let mut entries = Vec::with_capacity(count);
    let (mut tile, mut follows) = (0_u64, 0_u64);
    for (((step, run), length), offset) in steps.iter().zip(runs).zip(lengths).zip(offsets) {
        tile = tile.checked_add(*step)?;
        // Zero means right after the entry before; anything else is one too many.
        let offset = offset.checked_sub(1).unwrap_or(follows);
        follows = offset.checked_add(length)?;
        entries.push(Entry {
            first_tile: tile,
            run,
            offset,
            length,
        });
    }
    Some(entries)
}

/// Reads a number of seven bits to the byte, the lowest first.
fn number(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for shift in (0..64).step_by(7) {
        let (byte, after) = rest.split_first()?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// Where the tile at `step` along the Hilbert curve of the level `zoom` lies.
fn place(zoom: u8, step: u64) -> [u32; 2] {
    let (mut x, mut y, mut rest) = (0_u32, 0_u32, step);
    for level in 0..u32::from(zoom) {
        let side = 1_u32 << level;
        let across = u32::from(rest & 2 != 0);
        let down = u32::from(rest & 1 != 0) ^ across;
        if down == 0 {
            if across == 1 {
                x = side - 1 - x;
                y = side - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        x += side * across;
        y += side * down;
        rest >>= 2;
    }
    [x, y]
}
