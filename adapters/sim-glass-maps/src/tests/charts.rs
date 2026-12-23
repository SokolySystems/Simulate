use std::path::{Path, PathBuf};

use sim_glass::{Chart, ChartView, MapContent, MapDetail, MapProjection, MapView, Rect};

use super::{
    Picture, above,
    archive::{Sheet, WHITE},
    frame_of,
    from_above::{RECT, colour, farthest, marks, projection},
    gpu, maps, settle, settle_at,
    world::World,
};
use crate::{ChartArchive, ChartError, Charts, GlassMaps, palette};

/// Dover, Delaware.
const DOVER: [f64; 2] = [39.13, -75.47];

/// A directory of its own for one test, gone with the test.
struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        // A blank and a brace, which mean something else in an address.
        let path =
            std::env::temp_dir().join(format!("glass charts {{z}} {name} {}", std::process::id()));
        std::fs::create_dir_all(&path).expect("a directory");
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub(super) fn chart(rect: Rect, projection: MapProjection, chart: Chart, night: bool) -> MapView {
    MapView {
        id: "chart".to_owned(),
        rect,
        content: MapContent::Chart(ChartView {
            projection,
            chart,
            night,
        }),
    }
}

/// Maps with the charts of `directory` and a ground without vector tiles.
fn maps_with(gpu: &sim_render::HeadlessGpu, name: &'static str, charts: Charts) -> GlassMaps {
    let world = World {
        name,
        no_vectors: true,
        ..World::default()
    };
    maps(gpu, world.loader(), world.sources().with_charts(charts))
}

fn only_visual(path: &Path) -> Charts {
    let archive = ChartArchive::open_blocking(path).expect("an archive");
    Charts::default().with(Chart::Visual, archive)
}

fn middle(maps: &GlassMaps) -> [f64; 3] {
    Picture::of(maps, "chart", RECT).at(280, 325)
}

fn bare_ground(seen: [f64; 3]) -> bool {
    let ground = colour(palette::GROUND);
    (0..3).all(|c| (seen[c] - ground[c]).abs() < 3.0)
}

/// A chart lies under the panel's symbols: also turned, and looked at closer than its
/// finest tiles.
#[test]
fn a_chart_lies_where_the_projection_puts_it() {
    let gpu = gpu();
    let directory = Directory::new("registration");
    for (index, look) in [
        [39.13, -75.47, 10.2, 0.0],
        [39.13, -75.47, 9.34, 37.0],
        [61.17, -149.99, 8.7, 301.5],
        [21.32, -157.92, 12.4, 214.0],
    ]
    .into_iter()
    .enumerate()
    {
        let map = projection(look);
        let marks = marks(&map);
        let path = directory.file(&format!("{index}.pmtiles"));
        Sheet {
            about: [look[0], look[1]],
            marks: marks.clone(),
            zoom: map.zoom,
            zooms: [6, 11],
            ..Sheet::default()
        }
        .write(&path);
        let mut maps = maps_with(&gpu, "c0", only_visual(&path));
        let frame = frame_of(vec![chart(RECT, map, Chart::Visual, false)]);
        settle(&gpu, &mut maps, &frame);
        let picture = Picture::of(&maps, "chart", RECT);
        let error = farthest(&picture, &map, &marks, |[r, _, _]| {
            ((255.0 - r) / 245.0).clamp(0.0, 1.0)
        });
        tracing::info!("{look:?}: {error:.2} px");
        assert!(error <= 1.5, "{look:?}: {error:.2} px");
    }
}

/// By night the paper is dark and the ink light, and blue ink is still blue, magenta still
/// magenta.
#[test]
fn a_chart_is_light_on_dark_by_night() {
    let gpu = gpu();
    let directory = Directory::new("night");
    for (name, ink) in [("blue", [10, 70, 160]), ("magenta", [150, 20, 110])] {
        let path = directory.file(name);
        Sheet {
            marks: vec![DOVER],
            ink,
            ..Sheet::default()
        }
        .write(&path);
        let mut maps = maps_with(&gpu, "c1", only_visual(&path));
        let seen = [false, true].map(|night| {
            let map = projection([DOVER[0], DOVER[1], 10.0, 0.0]);
            settle(
                &gpu,
                &mut maps,
                &frame_of(vec![chart(RECT, map, Chart::Visual, night)]),
            );
            let picture = Picture::of(&maps, "chart", RECT);
            [picture.at(280, 325), picture.at(200, 325)]
        });
        let light = |[r, g, b]: [f64; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let [[day_ink, day_paper], [night_ink, night_paper]] = seen;
        assert!(
            light(day_paper) > 250.0 && light(day_ink) < 80.0,
            "{seen:?}"
        );
        assert!(
            light(night_paper) < 30.0 && light(night_ink) > 100.0,
            "{seen:?}"
        );
        // The same channel leads and the same one trails: the hue is the same.
        let order = |c: [f64; 3]| {
            let mut channels = [0, 1, 2];
            channels.sort_by(|a, b| c[*a].total_cmp(&c[*b]));
            channels
        };
        assert_eq!(order(day_ink), order(night_ink), "{name}: {seen:?}");
    }
}

/// Past the chart's edge, and far from any of its tiles, there is plain ground.
#[test]
fn there_is_plain_ground_where_a_chart_ends() {
    let gpu = gpu();
    let directory = Directory::new("edge");
    let path = directory.file("edge.pmtiles");
    Sheet {
        edge_deg: Some(DOVER[1]),
        ..Sheet::default()
    }
    .write(&path);
    let mut maps = maps_with(&gpu, "c2", only_visual(&path));
    let mut look = |[lat, lon]: [f64; 2]| {
        let map = projection([lat, lon, 10.0, 0.0]);
        settle(
            &gpu,
            &mut maps,
            &frame_of(vec![chart(RECT, map, Chart::Visual, false)]),
        );
        Picture::of(&maps, "chart", RECT)
    };
    let picture = look(DOVER);
    assert!(
        picture.at(100, 325)[0] > 250.0,
        "{:?}",
        picture.at(100, 325)
    );
    assert!(
        bare_ground(picture.at(460, 325)),
        "{:?}",
        picture.at(460, 325)
    );
    let picture = look([-33.9, 151.2]);
    assert!(
        bare_ground(picture.at(280, 325)),
        "{:?}",
        picture.at(280, 325)
    );
}

/// Where the finest tiles are missing the coarser ones stand in, and the picture is done.
#[test]
fn coarser_tiles_stand_in_for_missing_ones() {
    let gpu = gpu();
    let directory = Directory::new("coarse");
    let path = directory.file("coarse.pmtiles");
    Sheet {
        zooms: [0, 8],
        finest_elsewhere: Some(11),
        paper: |z| [z * 20, 0, 0],
        ..Sheet::default()
    }
    .write(&path);
    let mut maps = maps_with(&gpu, "c6", only_visual(&path));
    let map = projection([DOVER[0], DOVER[1], 10.94, 0.0]);
    settle(
        &gpu,
        &mut maps,
        &frame_of(vec![chart(RECT, map, Chart::Visual, false)]),
    );
    assert_eq!((middle(&maps)[0] / 20.0).round(), 8.0);
}

/// Charts whose archives are not there are left out by name, and drawn as plain ground.
#[test]
fn a_chart_not_at_hand_is_plain_ground() {
    let gpu = gpu();
    let directory = Directory::new("missing");
    Sheet::default().write(&directory.file("ifr_low.pmtiles"));
    let (charts, left_out) = Charts::in_directory_blocking(&directory.0);
    let missing: Vec<_> = left_out
        .iter()
        .map(|error| match error {
            ChartError::Missing { path } => path.file_name().expect("a name"),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(missing, ["vfr_sectional.pmtiles", "ifr_high.pmtiles"]);
    assert!(left_out[0].to_string().contains("vfr_sectional.pmtiles"));
    let mut maps = maps_with(&gpu, "c3", charts);
    let map = projection([DOVER[0], DOVER[1], 10.0, 0.0]);
    let mut look = |which| {
        settle(
            &gpu,
            &mut maps,
            &frame_of(vec![chart(RECT, map, which, false)]),
        );
        middle(&maps)
    };
    assert!(bare_ground(look(Chart::Visual)));
    assert!(look(Chart::LowEnroute)[0] > 250.0);
    assert!(bare_ground(look(Chart::HighEnroute)));
}

/// Files that no chart can be drawn from are refused before anything is drawn.
#[test]
fn a_file_that_is_no_chart_is_refused() {
    let directory = Directory::new("refused");
    let whole = Sheet {
        zooms: [0, 2],
        ..Sheet::default()
    }
    .bytes();
    let mut vector = whole.clone();
    vector[99] = 1;
    let cut_off = whole[..whole.len() - 1].to_vec();
    for (name, bytes, reason) in [
        ("text", b"not an archive".to_vec(), "not a PMTiles"),
        ("header", whole[..90].to_vec(), "within its header"),
        ("vector", vector, "not pictures"),
        ("cut", cut_off, "cut off"),
    ] {
        let path = directory.file(name);
        std::fs::write(&path, bytes).expect("the file is written");
        let error = ChartArchive::open_blocking(&path).expect_err(name);
        assert!(matches!(error, ChartError::Unsuitable { .. }), "{error:?}");
        assert!(error.to_string().contains(reason), "{error}");
    }
    let error = ChartArchive::open_blocking(&directory.0).expect_err("a directory");
    assert!(matches!(error, ChartError::Unreadable { .. }), "{error:?}");
}

/// A screen of finer pixels is given finer tiles.
#[test]
fn a_finer_screen_gets_finer_tiles() {
    let gpu = gpu();
    let directory = Directory::new("fine");
    let path = directory.file("fine.pmtiles");
    Sheet {
        paper: |z| [z * 20, 0, 0],
        ..Sheet::default()
    }
    .write(&path);
    let mut maps = maps_with(&gpu, "c4", only_visual(&path));
    let map = projection([DOVER[0], DOVER[1], 8.0, 0.0]);
    let frame = frame_of(vec![chart(RECT, map, Chart::Visual, false)]);
    let zoom_seen = [1.0, 2.0].map(|scale| {
        settle_at(&gpu, &mut maps, &frame, scale);
        let rgba = maps
            .read_rgba_blocking("chart")
            .expect("it exists")
            .expect("it reads back");
        (f64::from(rgba[rgba.len() / 2]) / 20.0).round()
    });
    assert_eq!(zoom_seen, [9.0, 10.0]);
}

/// The charts are credited while one is shown, and not for a page without one.
#[test]
fn a_chart_is_credited_while_it_is_shown() {
    let gpu = gpu();
    let directory = Directory::new("credit");
    let path = directory.file("credit.pmtiles");
    Sheet {
        zooms: [0, 8],
        reach: 1,
        paper: WHITE,
        ..Sheet::default()
    }
    .write(&path);
    let mut maps = maps_with(&gpu, "c5", only_visual(&path));
    let map = projection([DOVER[0], DOVER[1], 8.0, 0.0]);
    let mut credited = |view: MapView| {
        settle(&gpu, &mut maps, &frame_of(vec![view]));
        maps.attribution()
            .iter()
            .any(|credit| credit.contains("FAA"))
    };
    assert!(credited(chart(RECT, map, Chart::Visual, false)));
    assert!(
        !credited(chart(RECT, map, Chart::LowEnroute, false)),
        "none at hand"
    );
    assert!(credited(chart(RECT, map, Chart::Visual, true)));
    assert!(!credited(above(RECT, map, MapDetail::default())));
}
