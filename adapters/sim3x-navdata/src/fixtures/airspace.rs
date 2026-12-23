//! A PMTiles airspace archive with one level.

use std::collections::BTreeMap;
use std::io::Write;

use flate2::{Compression, write::GzEncoder};

const ZOOM: u32 = 7;
const EXTENT: f64 = 4_096.0;
const BUFFER: f64 = 64.0;

/// A rectangle of airspace, south, west, north and east, and what its tiles say of it.
pub(crate) struct Shelf {
    pub(crate) corners: [f64; 4],
    pub(crate) words: Vec<(&'static str, &'static str)>,
    pub(crate) numbers: Vec<(&'static str, i32)>,
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A length-delimited field of a protocol buffer.
fn message(out: &mut Vec<u8>, field: u64, body: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, body.len() as u64);
    out.extend(body);
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::fast());
    packer.write_all(bytes).unwrap();
    packer.finish().unwrap()
}

/// A place in tiles from the north-west corner of the level.
fn tiles_from_corner(lat: f64, lon: f64) -> [f64; 2] {
    let side = f64::from(1_u32 << ZOOM);
    let y = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0;
    [(lon + 180.0) / 360.0 * side, y * side]
}

/// The tile's part of a shelf, clipped with a margin as the real tiles are.
fn feature(
    shelf: &Shelf,
    x: u32,
    y: u32,
    keys: &mut Vec<String>,
    values: &mut Vec<Vec<u8>>,
) -> Vec<u8> {
    let [south, west, north, east] = shelf.corners;
    let on_tile = |[u, v]: [f64; 2]| {
        [(u, x), (v, y)].map(|(tiles, tile)| {
            let units = (tiles - f64::from(tile)) * EXTENT;
            units.round().clamp(-BUFFER, EXTENT + BUFFER) as i64
        })
    };
    let [left, top] = on_tile(tiles_from_corner(north, west));
    let [right, bottom] = on_tile(tiles_from_corner(south, east));
    let mut geometry = Vec::new();
    let mut pen = [0, 0];
    let ring = [[left, top], [right, top], [right, bottom], [left, bottom]];
    for (at, corner) in ring.into_iter().enumerate() {
        // One move, three lines, then close.
        match at {
            0 => varint(&mut geometry, 1 << 3 | 1),
            1 => varint(&mut geometry, 3 << 3 | 2),
            _ => {}
        }
        for axis in 0..2 {
            let step = corner[axis] - pen[axis];
            varint(&mut geometry, ((step << 1) ^ (step >> 63)) as u64);
        }
        pen = corner;
    }
    varint(&mut geometry, 1 << 3 | 7);

    let mut tags = Vec::new();
    let words = shelf.words.iter().map(|(key, word)| {
        let mut value = Vec::new();
        message(&mut value, 1, word.as_bytes());
        (*key, value)
    });
    let numbers = shelf.numbers.iter().map(|(key, number)| {
        let mut value = vec![4 << 3];
        varint(&mut value, *number as u64);
        (*key, value)
    });
    for (key, value) in words.chain(numbers) {
        varint(&mut tags, keys.len() as u64);
        varint(&mut tags, values.len() as u64);
        keys.push(key.to_owned());
        values.push(value);
    }
    let mut feature = Vec::new();
    message(&mut feature, 2, &tags);
    feature.extend([3 << 3, 3]);
    message(&mut feature, 4, &geometry);
    feature
}

fn tile(shelves: &[&Shelf], x: u32, y: u32) -> Vec<u8> {
    let (mut keys, mut values) = (Vec::new(), Vec::new());
    let features: Vec<Vec<u8>> = shelves
        .iter()
        .map(|shelf| feature(shelf, x, y, &mut keys, &mut values))
        .collect();
    let mut layer = Vec::new();
    message(&mut layer, 1, b"airspace");
    features
        .iter()
        .for_each(|body| message(&mut layer, 2, body));
    keys.iter()
        .for_each(|key| message(&mut layer, 3, key.as_bytes()));
    values
        .iter()
        .for_each(|value| message(&mut layer, 4, value));
    layer.push(5 << 3);
    varint(&mut layer, EXTENT as u64);
    layer.extend([15 << 3, 2]);
    let mut tile = Vec::new();
    message(&mut tile, 3, &layer);
    tile
}

/// The number of a tile along the archive's curve through all levels.
fn tile_number(mut x: u32, mut y: u32) -> u64 {
    let mut number = ((1_u64 << (2 * ZOOM)) - 1) / 3;
    let mut side = 1_u32 << (ZOOM - 1);
    while side > 0 {
        let (across, down) = (u32::from(x & side != 0), u32::from(y & side != 0));
        number += u64::from(side) * u64::from(side) * u64::from((3 * across) ^ down);
        if down == 0 {
            if across == 1 {
                x = (side - 1).wrapping_sub(x) & (side - 1);
                y = (side - 1).wrapping_sub(y) & (side - 1);
            }
            std::mem::swap(&mut x, &mut y);
        }
        x &= side - 1;
        y &= side - 1;
        side >>= 1;
    }
    number
}

fn directory(entries: &[(u64, u64, usize, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(&mut out, entries.len() as u64);
    let mut last = 0;
    for (tile, ..) in entries {
        varint(&mut out, tile - last);
        last = *tile;
    }
    entries.iter().for_each(|entry| varint(&mut out, entry.1));
    entries
        .iter()
        .for_each(|entry| varint(&mut out, entry.2 as u64));
    entries
        .iter()
        .for_each(|entry| varint(&mut out, entry.3 as u64 + 1));
    out
}

/// An archive of `shelves`, each cut into the tiles it touches, their directory one level
/// below the root as in an archive of thousands of tiles.
pub(crate) fn airspace_archive(shelves: &[Shelf]) -> Vec<u8> {
    let mut touched: BTreeMap<u64, (u32, u32, Vec<&Shelf>)> = BTreeMap::new();
    for shelf in shelves {
        let [south, west, north, east] = shelf.corners;
        let [left, top] = tiles_from_corner(north, west);
        let [right, bottom] = tiles_from_corner(south, east);
        for x in left as u32..=right as u32 {
            for y in top as u32..=bottom as u32 {
                let tile = touched
                    .entry(tile_number(x, y))
                    .or_insert((x, y, Vec::new()));
                tile.2.push(shelf);
            }
        }
    }
    let (mut data, mut entries) = (Vec::new(), Vec::new());
    for (number, (x, y, shelves)) in &touched {
        let packed = gzip(&tile(shelves, *x, *y));
        entries.push((*number, 1, packed.len(), data.len()));
        data.extend(packed);
    }
    let leaf = gzip(&directory(&entries));
    let root = gzip(&directory(&[(entries[0].0, 0, leaf.len(), 0)]));
    let metadata = gzip(br#"{"name":"Test airspace (2026-10-29 / AIRAC 2611)"}"#);
    let mut archive = b"PMTiles\x03".to_vec();
    let mut offset = 127;
    for part in [&root, &metadata, &leaf, &data] {
        archive.extend((offset as u64).to_le_bytes());
        archive.extend((part.len() as u64).to_le_bytes());
        offset += part.len();
    }
    archive.extend([entries.len() as u64; 3].map(u64::to_le_bytes).concat());
    // Clustered, gzip inside and out, vector tiles, one level.
    archive.extend([1, 2, 2, 1, ZOOM as u8, ZOOM as u8]);
    archive.resize(127, 0);
    archive.extend([root, metadata, leaf, data].concat());
    archive
}
