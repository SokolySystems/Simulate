//! A tile server in memory whose ground is told by a few numbers.

use std::sync::Arc;

use maplibre::io::{
    resource_loader::SharedLoader,
    source_client::{ByteRange, HttpClient, SourceFetchError},
};
use sim_maplibre::SceneryEndpoints;

use crate::{Charts, MapSources};

/// Units a vector tile is divided in.
const EXTENT: f64 = 4096.0;
/// Height of a hill's top, metres.
pub(super) const HILL_M: f64 = 2800.0;
/// Last zoom there are tiles for.
const DEEPEST: u8 = 14;
/// Side of a height tile, pixels.
const SIDE: u32 = 256;
/// Half the side of a pond, pixels.
const POND_PX: f64 = 7.0;
/// Radius of a hill, pixels.
const HILL_PX: f64 = 14.0;

/// The ground a test draws: flat at one height, with marks at known places.
#[derive(Clone, Debug, Default)]
pub(super) struct World {
    /// Names this world's tiles apart from another's.
    pub(super) name: &'static str,
    /// Height of the plain, metres.
    pub(super) plain_m: f64,
    /// Latitudes and longitudes of round hills with a flat top.
    pub(super) hills: Vec<[f64; 2]>,
    /// Latitudes and longitudes of square ponds.
    pub(super) ponds: Vec<[f64; 2]>,
    /// Zoom of the map the marks are a few pixels large on.
    pub(super) zoom: f64,
    /// The server knows of no vector tiles.
    pub(super) no_vectors: bool,
}

/// Fractions of the world east and south of its corner, by the Web Mercator formula.
pub(super) fn mercator([lat, lon]: [f64; 2]) -> [f64; 2] {
    let s = lat.to_radians().sin();
    let y = 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI);
    [(lon + 180.0) / 360.0, y]
}

/// The way from `from` to `to` round the world, whichever is shorter.
fn east(from: f64, to: f64) -> f64 {
    (to - from + 0.5).rem_euclid(1.0) - 0.5
}

impl World {
    pub(super) fn loader(&self) -> SharedLoader {
        SharedLoader::new(Server(Arc::new(self.clone())))
    }

    pub(super) fn sources(&self) -> MapSources {
        MapSources {
            endpoints: SceneryEndpoints {
                dem_tiles: format!("https://{}.test/heights/{{z}}/{{x}}/{{y}}.png", self.name),
                dem_maxzoom: DEEPEST,
                ortho_tiles: String::new(),
                ortho_maxzoom: 0,
                vector_tilejson: (!self.no_vectors)
                    .then(|| format!("https://{}.test/plan", self.name)),
                nasr_airspace: None,
            },
            glyphs: None,
            charts: Charts::default(),
        }
    }

    fn tile_json(&self) -> Vec<u8> {
        format!(
            r#"{{"tilejson":"3.0.0","minzoom":0,"maxzoom":{DEEPEST},
                "tiles":["https://{}.test/plan/{{z}}/{{x}}/{{y}}.pbf"]}}"#,
            self.name
        )
        .into_bytes()
    }

    /// Where `place` falls in the tile, as fractions of its side.
    pub(super) fn within([z, x, y]: [u32; 3], place: [f64; 2]) -> [f64; 2] {
        let tiles = f64::from(z).exp2();
        let [px, py] = mercator(place);
        let middle = (f64::from(x) + 0.5) / tiles;
        [east(middle, px) * tiles + 0.5, py * tiles - f64::from(y)]
    }

    /// Size of what is `pixels` large on a map at `zoom`, as a fraction of the side of a tile at zoom `z`.
    pub(super) fn mark(pixels: f64, z: u32, zoom: f64) -> f64 {
        pixels / 512.0 * (f64::from(z) - zoom).exp2()
    }

    fn heights(&self, tile: [u32; 3]) -> Vec<u8> {
        let radius = Self::mark(HILL_PX, tile[0], self.zoom);
        let hills: Vec<_> = self.hills.iter().map(|p| Self::within(tile, *p)).collect();
        let picture = image::RgbImage::from_fn(SIDE, SIDE, |column, row| {
            let at = [column, row].map(|n| (f64::from(n) + 0.5) / f64::from(SIDE));
            // A flank two samples wide keeps the hill's middle where it is between them.
            let rise: f64 = hills
                .iter()
                .map(|hill| {
                    let away = (at[0] - hill[0]).hypot(at[1] - hill[1]);
                    ((radius - away) * f64::from(SIDE) / 2.0 + 0.5).clamp(0.0, 1.0)
                })
                .fold(0.0, f64::max);
            let packed =
                ((self.plain_m + rise * (HILL_M - self.plain_m) + 32_768.0) * 256.0) as u32;
            let [_, r, g, b] = packed.to_be_bytes();
            image::Rgb([r, g, b])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("a PNG");
        png.into_inner()
    }

    fn plan(&self, tile: [u32; 3]) -> Vec<u8> {
        let half = Self::mark(POND_PX, tile[0], self.zoom);
        let squares = self.ponds.iter().filter_map(|pond| {
            let [x, y] = Self::within(tile, *pond);
            let near = |v: f64| v > -half && v < 1.0 + half;
            (near(x) && near(y)).then(|| {
                [x - half, y - half, x + half, y + half].map(|v| (v * EXTENT).round() as i32)
            })
        });
        water_tile(squares)
    }

    fn answer(&self, url: &str) -> Option<Vec<u8>> {
        let path = url.strip_prefix(&format!("https://{}.test/", self.name))?;
        if path == "plan" {
            return (!self.no_vectors).then(|| self.tile_json());
        }
        let mut parts = path.split(['/', '.']);
        let kind = parts.next()?;
        let mut number = || parts.next()?.parse().ok();
        let tile = [number()?, number()?, number()?];
        match kind {
            "heights" => Some(self.heights(tile)),
            "plan" => Some(self.plan(tile)),
            _ => None,
        }
    }
}

struct Server(Arc<World>);

impl Clone for Server {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

#[async_trait::async_trait]
impl HttpClient for Server {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, SourceFetchError> {
        self.0
            .answer(url)
            .ok_or_else(|| SourceFetchError::not_found(url))
    }

    async fn fetch_range(&self, url: &str, _: ByteRange) -> Result<Vec<u8>, SourceFetchError> {
        Err(SourceFetchError::not_found(url))
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn bytes(out: &mut Vec<u8>, field: u64, content: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, content.len() as u64);
    out.extend_from_slice(content);
}

fn number(out: &mut Vec<u8>, field: u64, value: u64) {
    varint(out, field << 3);
    varint(out, value);
}

/// A vector tile whose `water` holds the squares `[left, top, right, bottom]`.
fn water_tile(squares: impl Iterator<Item = [i32; 4]>) -> Vec<u8> {
    let zigzag = |v: i32| ((v << 1) ^ (v >> 31)) as u32 as u64;
    let mut layer = Vec::new();
    bytes(&mut layer, 1, b"water");
    for [left, top, right, bottom] in squares {
        let mut path = Vec::new();
        // Move to the top left, then three lines clockwise, then close.
        for command in [
            1 << 3 | 1,
            zigzag(left),
            zigzag(top),
            3 << 3 | 2,
            zigzag(right - left),
            0,
            0,
            zigzag(bottom - top),
            zigzag(left - right),
            0,
            1 << 3 | 7,
        ] {
            varint(&mut path, command);
        }
        let mut feature = Vec::new();
        number(&mut feature, 3, 3);
        bytes(&mut feature, 4, &path);
        bytes(&mut layer, 2, &feature);
    }
    number(&mut layer, 5, EXTENT as u64);
    number(&mut layer, 15, 2);
    let mut tile = Vec::new();
    bytes(&mut tile, 3, &layer);
    tile
}
