use sim_glass::{MapDetail, MapProjection, Point, Rect, pt};
use sim_render::HeadlessGpu;

use super::{
    Picture, above, frame_of, gpu, maps, settle,
    world::{HILL_M, World},
};
use crate::{GlassMaps, palette};

pub(super) const RECT: Rect = Rect::new(520.0, 56.0, 560.0, 650.0);

/// Places of the marks in the map's own pixels: near every corner, and off the middle.
const PLACES: [[f32; 2]; 6] = [
    [48.0, 50.0],
    [510.0, 41.0],
    [60.0, 601.0],
    [505.0, 590.0],
    [301.0, 340.0],
    [180.0, 210.0],
];

/// Latitude, longitude, zoom and the bearing up.
const LOOKS: [[f64; 4]; 9] = [
    [39.68, -75.61, 11.08, 0.0],
    [39.68, -75.61, 9.34, 37.0],
    [39.68, -75.61, 7.34, 301.5],
    [0.0, 6.5, 5.4, 122.0],
    [68.4, 17.4, 8.7, 214.0],
    [-54.8, -68.3, 12.9, 77.7],
    [51.47, 179.95, 15.6, 349.0],
    [51.47, 17.95, 15.6, 349.0],
    [-16.8, 179.95, 9.2, 20.0],
];

pub(super) fn projection([lat_deg, lon_deg, zoom, up_true_deg]: [f64; 4]) -> MapProjection {
    MapProjection {
        lat_deg,
        lon_deg,
        zoom,
        up_true_deg,
        rect: RECT,
    }
}

pub(super) fn marks(map: &MapProjection) -> Vec<[f64; 2]> {
    PLACES
        .iter()
        .map(|[x, y]| map.unproject(pt(RECT.x + x, RECT.y + y)))
        .collect()
}

/// The farthest any mark is drawn from where the projection puts it, pixels.
pub(super) fn farthest(
    picture: &Picture,
    map: &MapProjection,
    marks: &[[f64; 2]],
    weight: impl Fn([f64; 3]) -> f64 + Copy,
) -> f64 {
    marks
        .iter()
        .map(|[lat, lon]| {
            let Point { x, y } = map.project(*lat, *lon);
            let about = [f64::from(x - RECT.x), f64::from(y - RECT.y)];
            let [cx, cy] = picture
                .centre_of(about, 38.0, weight)
                .unwrap_or([f64::INFINITY; 2]);
            (cx - about[0]).hypot(cy - about[1])
        })
        .fold(0.0, f64::max)
}

/// Draws the ground from farther off and then as `map` shows it, as a pilot zooms in.
fn come_closer(gpu: &HeadlessGpu, maps: &mut GlassMaps, map: MapProjection, detail: MapDetail) {
    let from_afar = MapProjection {
        zoom: map.zoom - 4.0,
        ..map
    };
    for map in [from_afar, map] {
        settle(gpu, maps, &frame_of(vec![above(RECT, map, detail)]));
    }
}

fn nothing_but(water: bool, topography: bool) -> MapDetail {
    MapDetail {
        topography,
        white: false,
        water,
        roads: false,
        places: false,
        borders: false,
        airport_surface: false,
        night: false,
    }
}

/// Lakes, roads and runways are drawn where the panel's symbols for them go.
#[test]
fn vector_marks_lie_where_the_projection_puts_them() {
    let gpu = gpu();
    for (index, look) in LOOKS.into_iter().enumerate() {
        let map = projection(look);
        let marks = marks(&map);
        let world = World {
            name: ["v0", "v1", "v2", "v3", "v4", "v5", "v6", "v7", "v8"][index],
            zoom: map.zoom,
            ponds: marks.clone(),
            ..World::default()
        };
        let mut maps = maps(&gpu, world.loader(), world.sources());
        come_closer(&gpu, &mut maps, map, nothing_but(true, false));
        let picture = Picture::of(&maps, "above", RECT);
        let blue = colour(palette::WATER)[2] - colour(palette::GROUND)[2];
        let error = farthest(&picture, &map, &marks, |[_, _, b]| {
            ((b - colour(palette::GROUND)[2]) / blue).clamp(0.0, 1.0)
        });
        tracing::info!("{look:?}: {error:.2} px");
        assert!(error <= 1.5, "{look:?}: {error:.2} px");
    }
}

/// On a white ground the lakes are pale, and the black letters over both can be read.
#[test]
fn a_white_ground_has_pale_water_on_it() {
    let gpu = gpu();
    let map = projection(LOOKS[0]);
    let marks = marks(&map);
    let world = World {
        name: "white",
        zoom: map.zoom,
        ponds: marks.clone(),
        ..World::default()
    };
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let detail = MapDetail {
        white: true,
        ..nothing_but(true, false)
    };
    come_closer(&gpu, &mut maps, map, detail);
    let picture = Picture::of(&maps, "above", RECT);
    let paint = palette::from_above(&detail);
    let [ground, water] = [paint.ground, paint.water].map(colour);
    let pale = |rgb: [f64; 3]| ((ground[0] - rgb[0]) / (ground[0] - water[0])).clamp(0.0, 1.0);
    let error = farthest(&picture, &map, &marks, pale);
    assert!(error <= 1.5, "{error:.2} px");
    for rgb in [ground, water] {
        assert!(rgb.iter().all(|part| *part > 180.0), "{rgb:?}");
    }
}

/// A hill is drawn at its own place however high it is: the map is flat.
#[test]
fn hills_lie_where_the_projection_puts_them() {
    let gpu = gpu();
    let (_, top) = palette::FROM_ABOVE
        .into_iter()
        .find(|(height, _)| *height == HILL_M)
        .expect("a colour of its own for the hills");
    let top = colour(top);
    for (index, mut look) in LOOKS.into_iter().enumerate() {
        // Closer in, one height sample covers more pixels than the error allowed.
        look[2] = look[2].min(14.0);
        let map = projection(look);
        let marks = marks(&map);
        let world = World {
            name: ["h0", "h1", "h2", "h3", "h4", "h5", "h6", "h7", "h8"][index],
            zoom: map.zoom,
            plain_m: 40.0,
            hills: marks.clone(),
            no_vectors: true,
            ..World::default()
        };
        let mut maps = maps(&gpu, world.loader(), world.sources());
        come_closer(&gpu, &mut maps, map, nothing_but(false, true));
        let picture = Picture::of(&maps, "above", RECT);
        // The top is flat, so no shading changes the colour of its height.
        let error = farthest(&picture, &map, &marks, |rgb| {
            let off: f64 = rgb.iter().zip(top).map(|(c, t)| (c - t).abs()).sum();
            (1.0 - off / 24.0).max(0.0)
        });
        tracing::info!("{look:?}: {error:.2} px");
        assert!(error <= 1.5, "{look:?}: {error:.2} px");
    }
}

pub(super) fn colour(hex: &str) -> [f64; 3] {
    let value = u32::from_str_radix(&hex[1..], 16).expect("a colour");
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b].map(f64::from)
}

/// Symbols are white, magenta and cyan: whatever the height, the ground stays dark enough
/// for the dimmest of them to stand out from it.
#[test]
fn the_ground_is_darker_than_any_symbol() {
    let luminance = |rgb: [f64; 3]| {
        let [r, g, b] = rgb.map(|v| (v / 255.0).powf(2.2));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let magenta = luminance([255.0, 0.0, 255.0]);
    for (_, hex) in palette::FROM_ABOVE.iter().take(8) {
        let ground = luminance(colour(hex));
        let contrast = (magenta + 0.05) / (ground + 0.05);
        assert!(contrast >= 2.0, "{hex}: {contrast:.2}");
    }
}
