use std::time::Duration;

use sim_glass::{ConformalView, MapDetail, MapProjection, MapView, Rect, UnitFrame};

use super::{
    Picture, above, ahead, engine, frame_of, from_above::colour, gpu, maps, settle, world::World,
};
use crate::{GlassMapError, GlassMaps, Pacing, palette};

const RECT: Rect = Rect::new(20.0, 60.0, 160.0, 120.0);

fn moving_map(id: &str, detail: MapDetail) -> MapView {
    let projection = MapProjection {
        lat_deg: 39.68,
        lon_deg: -75.61,
        zoom: 11.0,
        up_true_deg: 0.0,
        rect: RECT,
    };
    MapView {
        id: id.to_owned(),
        ..above(RECT, projection, detail)
    }
}

fn windscreen(id: &str) -> MapView {
    MapView {
        id: id.to_owned(),
        ..ahead(
            RECT,
            ConformalView {
                lat_deg: 39.68,
                lon_deg: -75.61,
                height_msl_m: 900.0,
                heading_true_deg: 30.0,
                pitch_deg: 0.0,
                bank_deg: 0.0,
                pixels_per_degree: 8.0,
                boresight: [80.0, 40.0],
            },
        )
    }
}

fn names(maps: &GlassMaps) -> Vec<&str> {
    let mut names: Vec<_> = maps.pictures().iter().map(|picture| picture.id).collect();
    names.sort_unstable();
    names
}

fn seconds(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn plain(name: &'static str) -> World {
    World {
        name,
        plain_m: 100.0,
        ..World::default()
    }
}

/// The first frame already shows land under a sky, from the windscreen, and the dark ground
/// of a map from above, though no tile has come.
#[test]
fn there_is_a_picture_before_there_are_tiles() {
    let gpu = gpu();
    let world = World {
        no_vectors: true,
        ..plain("first")
    };
    let unhurried = Pacing {
        budget: Duration::from_secs(60),
        ..Pacing::default()
    };
    let mut maps = maps(&gpu, world.loader(), world.sources()).with_pacing(unhurried);
    let mut offline =
        maps_without_answers(&gpu, crate::MapSources::catalog(8)).with_pacing(unhurried);
    for maps in [&mut maps, &mut offline] {
        let detail = MapDetail::default();
        let frame = frame_of(vec![moving_map("map", detail), windscreen("ahead")]);
        maps.draw(seconds(1), &frame, 1.0).expect("it draws");
        assert_eq!(names(maps), ["ahead", "map"]);
        let picture = Picture::of(maps, "ahead", RECT);
        let [_, g, b] = picture.at(80, 5);
        assert!(b > g + 40.0, "sky above: {:?}", picture.at(80, 5));
        let [r, g, b] = picture.at(80, 110);
        assert!(
            g > b + 20.0 && g > r,
            "land below: {:?}",
            picture.at(80, 110)
        );
        let ground = Picture::of(maps, "map", RECT).at(80, 60);
        assert!(ground.iter().all(|c| *c < 100.0), "dark: {ground:?}");
    }
}

/// Maps whose every request fails.
fn maps_without_answers(gpu: &sim_render::HeadlessGpu, sources: crate::MapSources) -> GlassMaps {
    let silent = World {
        name: "silent",
        ..World::default()
    };
    maps(gpu, silent.loader(), sources)
}

/// Turning a page keeps its maps for a while, and then lets them go.
#[test]
fn a_map_no_frame_asks_for_is_dropped_after_a_while() {
    let gpu = gpu();
    let world = plain("kept");
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let both = frame_of(vec![
        moving_map("map", MapDetail::default()),
        windscreen("ahead"),
    ]);
    let one = frame_of(vec![windscreen("ahead")]);
    maps.draw(seconds(100), &both, 1.0).expect("it draws");
    maps.draw(seconds(120), &one, 1.0).expect("it draws");
    assert_eq!(names(&maps), ["ahead", "map"]);
    maps.draw(seconds(140), &one, 1.0).expect("it draws");
    assert_eq!(names(&maps), ["ahead"]);
}

/// A map that cannot be drawn is reported and does not keep the others from being drawn.
#[test]
fn a_map_that_fails_leaves_the_others_alone() {
    let gpu = gpu();
    let world = plain("failing");
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let mut lost = moving_map("lost", MapDetail::default());
    lost.rect.w = 0.0;
    let frame = frame_of(vec![lost, windscreen("ahead")]);
    let error = maps.draw(seconds(1), &frame, 1.0).expect_err("one fails");
    assert!(
        matches!(&error, GlassMapError::View { id, .. } if id == "lost"),
        "{error}"
    );
    assert_eq!(names(&maps), ["ahead"]);
}

/// With no time to spare each frame draws one map, and the maps take turns.
#[test]
fn maps_take_turns_when_time_is_short() {
    let gpu = gpu();
    let world = plain("turns");
    let mut maps = maps(&gpu, world.loader(), world.sources()).with_pacing(Pacing {
        budget: Duration::ZERO,
        ..Pacing::default()
    });
    let ids = ["a", "b", "c"];
    let frame = frame_of(ids.map(|id| moving_map(id, MapDetail::default())).to_vec());
    for (step, drawn) in (1..).zip(ids) {
        maps.draw(seconds(step), &frame, 1.0).expect("it draws");
        assert_eq!(maps.pictures().len() as u64, step);
        assert!(names(&maps).contains(&drawn));
    }
}

/// A name may come to stand for a map of the other kind, of another size.
#[test]
fn a_name_can_change_what_it_shows() {
    let gpu = gpu();
    let world = plain("changing");
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let mut view = windscreen("pane");
    for (step, view) in (1..).zip([moving_map("pane", MapDetail::default()), view.clone(), {
        view.rect.w = 300.0;
        view
    }]) {
        let rect = view.rect;
        maps.draw(seconds(step), &frame_of(vec![view]), 1.0)
            .expect("it draws");
        assert_eq!(names(&maps), ["pane"]);
        let picture = Picture::of(&maps, "pane", rect);
        assert_eq!(picture.width as f32, rect.w);
    }
}

/// Water, a switch of its own, goes and comes back from the tiles at hand.
#[test]
fn a_switch_of_the_map_shows_and_hides_its_part() {
    let gpu = gpu();
    let world = World {
        zoom: 9.0,
        ponds: vec![[39.68, -75.61]],
        ..plain("switched")
    };
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let blue = colour(palette::WATER)[2];
    let shows = |maps: &mut GlassMaps, water: bool| {
        let detail = MapDetail {
            water,
            ..MapDetail::default()
        };
        settle(&gpu, maps, &frame_of(vec![moving_map("map", detail)]));
        let [_, _, b] = Picture::of(maps, "map", RECT).at(80, 60);
        (b - blue).abs() < 6.0
    };
    assert!(shows(&mut maps, true));
    assert!(!shows(&mut maps, false));
    assert!(shows(&mut maps, true));
}

/// The panel's textures hold colours as written; an engine that encodes them is refused.
#[test]
fn an_engine_that_encodes_colours_itself_is_refused() {
    let gpu = gpu();
    let world = plain("encoded");
    let engine = sim_maplibre::SharedMapRuntime::new(
        super::host(&gpu),
        sim_maplibre::CockpitDeviceTier::Desktop,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        Some(world.loader()),
    )
    .expect("a map engine");
    assert!(matches!(
        GlassMaps::new(engine, world.sources()),
        Err(GlassMapError::ColourFormat { .. })
    ));
}

/// Twice the pixels for the same frame, on a finer screen.
#[test]
fn a_finer_screen_gets_a_finer_picture() {
    let gpu = gpu();
    let world = plain("fine");
    let mut maps = GlassMaps::new(engine(&gpu, world.loader()), world.sources()).expect("maps");
    let frame: UnitFrame = frame_of(vec![moving_map("map", MapDetail::default())]);
    maps.draw(seconds(1), &frame, 2.0).expect("it draws");
    let rgba = maps
        .read_rgba_blocking("map")
        .expect("it exists")
        .expect("it reads back");
    assert_eq!(rgba.len(), 320 * 240 * 4);
}

/// At night the land gives less light and a lake stands out from it more.
#[test]
fn a_map_for_the_night_is_darker_and_its_marks_stand_out_more() {
    let gpu = gpu();
    let world = World {
        zoom: 9.0,
        ponds: vec![[39.68, -75.61]],
        ..plain("night")
    };
    let mut maps = maps(&gpu, world.loader(), world.sources());
    let mut look = |night: bool| {
        let detail = MapDetail {
            night,
            ..MapDetail::default()
        };
        settle(&gpu, &mut maps, &frame_of(vec![moving_map("map", detail)]));
        let picture = Picture::of(&maps, "map", RECT);
        let light = |[r, g, b]: [f64; 3]| r + g + b;
        (light(picture.at(5, 5)), light(picture.at(80, 60)))
    };
    let (land, lake) = look(false);
    let (dark_land, dark_lake) = look(true);
    assert!(dark_land < land * 0.6, "{dark_land} {land}");
    let stands_out = |land: f64, lake: f64| (lake + 1.0) / (land + 1.0);
    let (by_day, at_night) = (stands_out(land, lake), stands_out(dark_land, dark_lake));
    assert!(at_night > by_day * 1.2, "{at_night} {by_day}");
    assert_eq!(look(false), (land, lake), "and back");
}
