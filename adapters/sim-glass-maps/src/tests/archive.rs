//! Tiny chart archives written on the spot.

use std::path::Path;

use super::world::{World, mercator};

/// Side of a tile, pixels.
const SIDE: u32 = 256;
/// Side of a mark, pixels of the map.
const MARK_PX: f64 = 12.0;
/// Bytes of an archive's header.
const HEADER: usize = 127;

/// What a test's chart looks like about one place.
#[derive(Clone, Debug)]
pub(super) struct Sheet {
    /// Latitude and longitude there are tiles about.
    pub(super) about: [f64; 2],
    /// Tiles east, west, north and south of the one that place is in.
    pub(super) reach: i64,
    /// The coarsest and the finest zoom.
    pub(super) zooms: [u8; 2],
    /// The finest zoom the archive says it has, when other places have finer tiles.
    pub(super) finest_elsewhere: Option<u8>,
    /// Latitudes and longitudes of square marks.
    pub(super) marks: Vec<[f64; 2]>,
    /// Zoom of the map the marks are a few pixels large on.
    pub(super) zoom: f64,
    /// Colour of the paper at a zoom.
    pub(super) paper: fn(u8) -> [u8; 3],
    /// Colour of the marks.
    pub(super) ink: [u8; 3],
    /// Longitude the chart ends at, transparent beyond.
    pub(super) edge_deg: Option<f64>,
}

pub(super) const WHITE: fn(u8) -> [u8; 3] = |_| [255; 3];

impl Default for Sheet {
    fn default() -> Self {
        Self {
            about: [39.13, -75.47],
            reach: 3,
            zooms: [0, 11],
            finest_elsewhere: None,
            marks: Vec::new(),
            zoom: 10.0,
            paper: WHITE,
            ink: [10, 70, 160],
            edge_deg: None,
        }
    }
}

impl Sheet {
    fn picture(&self, tile: [u32; 3]) -> Vec<u8> {
        let half = World::mark(MARK_PX / 2.0, tile[0], self.zoom);
        let marks: Vec<_> = self.marks.iter().map(|p| World::within(tile, *p)).collect();
        // Straight from the tile's own side: what lies west of the edge is chart all the way.
        let edge = self.edge_deg.map(|lon| {
            mercator([self.about[0], lon])[0] * f64::from(tile[0]).exp2() - f64::from(tile[1])
        });
        let paper = (self.paper)(tile[0] as u8);
        let texel = 1.0 / f64::from(SIDE);
        let picture = image::RgbaImage::from_fn(SIDE, SIDE, |column, row| {
            let at = [column, row].map(|n| (f64::from(n) + 0.5) * texel);
            if edge.is_some_and(|edge| at[0] > edge) {
                return image::Rgba([0; 4]);
            }
            // The share of the pixel the ink covers keeps a mark's middle where it is.
            let ink = marks
                .iter()
                .map(|mark| {
                    let along =
                        |n: usize| ((half - (at[n] - mark[n]).abs()) / texel + 0.5).clamp(0.0, 1.0);
                    along(0) * along(1)
                })
                .fold(0.0, f64::max);
            let mixed = |n: usize| {
                (f64::from(paper[n]) * (1.0 - ink) + f64::from(self.ink[n]) * ink).round() as u8
            };
            image::Rgba([mixed(0), mixed(1), mixed(2), 255])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("a PNG");
        png.into_inner()
    }

    /// Every tile there is, by its number in the archive.
    fn tiles(&self) -> Vec<(u64, Vec<u8>)> {
        let mut tiles = Vec::new();
        for z in self.zooms[0]..=self.zooms[1] {
            let across = 1_i64 << z;
            let [x, y] = mercator(self.about).map(|v| (v * across as f64) as i64);
            let near = |v: i64| (v - self.reach).max(0)..=(v + self.reach).min(across - 1);
            for (x, y) in near(x).flat_map(|x| near(y).map(move |y| (x, y))) {
                let picture = self.picture([u32::from(z), x as u32, y as u32]);
                tiles.push((number(z, [x, y]), picture));
            }
        }
        tiles.sort_by_key(|(id, _)| *id);
        tiles
    }

    /// Writes the archive to `path`.
    pub(super) fn write(&self, path: &Path) {
        std::fs::write(path, self.bytes()).expect("the archive is written");
    }

    /// The archive: its header, one directory, and the tiles in order.
    pub(super) fn bytes(&self) -> Vec<u8> {
        let tiles = self.tiles();
        let mut directory = Vec::new();
        varint(&mut directory, tiles.len() as u64);
        let mut last = 0;
        for (id, _) in &tiles {
            varint(&mut directory, id - last);
            last = *id;
        }
        for _ in &tiles {
            varint(&mut directory, 1);
        }
        for (_, picture) in &tiles {
            varint(&mut directory, picture.len() as u64);
        }
        for index in 0..tiles.len() {
            // The first tile starts the data, and each other follows the one before it.
            varint(&mut directory, u64::from(index == 0));
        }
        let start = HEADER + directory.len();
        let data: usize = tiles.iter().map(|(_, picture)| picture.len()).sum();
        let words = [HEADER, directory.len(), start, 0, start, 0, start, data];
        let mut archive = b"PMTiles\x03".to_vec();
        for word in words.into_iter().chain([tiles.len(); 3]) {
            archive.extend((word as u64).to_le_bytes());
        }
        // In order, nothing compressed, PNG.
        let [coarsest, finest] = self.zooms;
        let finest = self.finest_elsewhere.unwrap_or(finest);
        archive.extend([1, 1, 1, 2, coarsest, finest]);
        for degrees in [-180.0, -85.0, 180.0, 85.0] {
            archive.extend(((degrees * 1e7) as i32).to_le_bytes());
        }
        archive.resize(HEADER, 0);
        archive.extend(directory);
        for (_, picture) in tiles {
            archive.extend(picture);
        }
        archive
    }
}

/// A tile's number: those of every coarser zoom come first, then its place on the Hilbert
/// curve through its own.
fn number(z: u8, [mut x, mut y]: [i64; 2]) -> u64 {
    let across = 1_i64 << z;
    let before = ((1_u64 << (2 * u32::from(z))) - 1) / 3;
    let mut along = 0;
    let mut side = across / 2;
    while side > 0 {
        let (right, down) = (i64::from(x & side > 0), i64::from(y & side > 0));
        along += side * side * ((3 * right) ^ down);
        if down == 0 {
            if right == 1 {
                (x, y) = (across - 1 - x, across - 1 - y);
            }
            (x, y) = (y, x);
        }
        side /= 2;
    }
    before + along as u64
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}
