//! Pictures of real ground for a person to look at, and the time they take.
//!
//! Both need the public tile servers or a cache of their tiles, so neither runs unless asked:
//! `SIM_GLASS_MAPS_OUT` names the directory the pictures go to and `SIM_GLASS_MAPS_CACHE`
//! the one the tiles are kept in.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use maplibre::io::resource_loader::SharedLoader;
use sim_glass::{ConformalView, MapDetail, MapProjection, MapView, Rect, UnitFrame};
use sim_maplibre::HybridTileLoader;
use sim_render::HeadlessGpu;

use super::{above, ahead, frame_of, gpu, maps};
use crate::{GlassMaps, MapSources};

const NM_M: f64 = 1852.0;
const MAP: Rect = Rect::new(570.0, 60.0, 560.0, 650.0);
const HALF: Rect = Rect::new(0.0, 56.0, 562.0, 684.0);
const FULL: Rect = Rect::new(0.0, 56.0, 1122.0, 684.0);

fn directory(variable: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var(variable).unwrap_or_else(|_| {
        panic!("{variable} names a directory");
    }));
    std::fs::create_dir_all(&path).expect("the directory");
    path
}

fn real_world() -> (SharedLoader, MapSources) {
    let sources = MapSources::real_world();
    let loader = HybridTileLoader::new(None, Some(directory("SIM_GLASS_MAPS_CACHE")))
        .with_ocean_drape(sources.endpoints.vector_tilejson.clone())
        .into_shared_loader();
    (loader, sources)
}

/// A map with `range_nm` from the aircraft in its middle to its nearest edge.
fn moving_map(place: [f64; 2], range_nm: f64, up_true_deg: f64) -> MapView {
    let projection = MapProjection {
        lat_deg: place[0],
        lon_deg: place[1],
        zoom: MapProjection::zoom_for(place[0], range_nm * NM_M, f64::from(MAP.w) / 2.0),
        up_true_deg,
        rect: MAP,
    };
    above(MAP, projection, MapDetail::default())
}

/// Terrain ahead from `feet` above the sea.
fn windscreen(rect: Rect, place: [f64; 2], feet: f64, [heading, pitch, bank]: [f64; 3]) -> MapView {
    ahead(
        rect,
        ConformalView {
            lat_deg: place[0],
            lon_deg: place[1],
            height_msl_m: feet * 0.3048,
            heading_true_deg: heading,
            pitch_deg: pitch,
            bank_deg: bank,
            pixels_per_degree: 14.6,
            boresight: [f64::from(rect.w) / 2.0, 255.0],
        },
    )
}

/// Draws `frame` in real time since `started` until nothing is on its way, or for `limit`.
fn wait_for_tiles(
    gpu: &HeadlessGpu,
    maps: &mut GlassMaps,
    frame: &UnitFrame,
    (started, limit, scale): (Instant, Duration, f64),
) {
    loop {
        maps.draw(started.elapsed(), frame, scale)
            .expect("the maps draw");
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the GPU finishes");
        if maps.settled() {
            tracing::info!("settled after {:?}", started.elapsed());
            return;
        }
        if started.elapsed() > limit {
            tracing::info!("tiles still on their way after {limit:?}");
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn save(maps: &GlassMaps, view: &MapView, name: &str) {
    let rgba = maps
        .read_rgba_blocking(&view.id)
        .expect("the map exists")
        .expect("it reads back");
    let path = directory("SIM_GLASS_MAPS_OUT").join(format!("{name}.png"));
    let [width, height] = [view.rect.w as u32, view.rect.h as u32];
    image::save_buffer(&path, &rgba, width, height, image::ColorType::Rgba8).expect("a PNG");
    tracing::info!("{}", path.display());
}

#[test]
#[ignore = "draws real tiles for a person to look at"]
fn pictures_of_real_ground() {
    const WILMINGTON: [f64; 2] = [39.68, -75.61];
    let gpu = gpu();
    let (loader, sources) = real_world();
    let mut maps = maps(&gpu, loader, sources);
    let views = [
        ("map-0.1nm", moving_map(WILMINGTON, 0.1, 0.0)),
        ("map-0.25nm", moving_map(WILMINGTON, 0.25, 0.0)),
        ("map-0.5nm", moving_map(WILMINGTON, 0.5, 0.0)),
        ("map-1nm", moving_map(WILMINGTON, 1.0, 0.0)),
        ("map-3nm", moving_map(WILMINGTON, 3.0, 0.0)),
        ("map-10nm", moving_map(WILMINGTON, 10.0, 0.0)),
        ("map-10nm-track-up", moving_map(WILMINGTON, 10.0, 305.0)),
        ("map-40nm", moving_map(WILMINGTON, 40.0, 0.0)),
        ("map-150nm", moving_map(WILMINGTON, 150.0, 0.0)),
        ("map-alps-20nm", moving_map([46.22, 7.33], 20.0, 0.0)),
        (
            "ahead-wilmington-1500ft",
            windscreen(HALF, [39.60, -75.55], 1500.0, [305.0, 0.0, 0.0]),
        ),
        (
            "ahead-wilmington-final",
            windscreen(HALF, [39.6553, -75.5700], 800.0, [308.0, -2.5, 0.0]),
        ),
        (
            "ahead-ridge-1500ft",
            windscreen(HALF, [38.66, -78.48], 1500.0, [100.0, 1.0, 0.0]),
        ),
        (
            "ahead-ridge-1500ft-bank",
            windscreen(HALF, [38.66, -78.48], 1500.0, [100.0, 4.0, 25.0]),
        ),
        (
            "ahead-ridge-1500ft-full",
            windscreen(FULL, [38.66, -78.48], 1500.0, [100.0, 1.0, 0.0]),
        ),
        (
            "ahead-sion-6000ft-full",
            windscreen(FULL, [46.20, 7.25], 6000.0, [60.0, 2.0, 0.0]),
        ),
    ];
    let only = std::env::var("SIM_GLASS_MAPS_ONLY").unwrap_or_default();
    for (name, view) in views {
        if !name.contains(&only) {
            continue;
        }
        let frame = frame_of(vec![view.clone()]);
        let patience = (Instant::now(), Duration::from_secs(40), 1.0);
        wait_for_tiles(&gpu, &mut maps, &frame, patience);
        save(&maps, &view, name);
    }
}

/// What a full display costs a frame while the aircraft flies and turns: the CPU time to
/// record its maps, and the time until the GPU has drawn them. The figures go to
/// `frame-times.txt` beside the pictures: a release build of the engine compiles logging out.
#[test]
#[ignore = "measures time, over real tiles and in a release build"]
fn time_of_a_full_display() {
    let gpu = gpu();
    let (loader, sources) = real_world();
    let mut report = Vec::new();
    for (name, scale) in [("one pixel a pixel", 1.0), ("two pixels a pixel", 2.0)] {
        let mut maps = maps(&gpu, loader.clone(), sources.clone());
        let frame = |step: u32| {
            let t = f64::from(step) / 60.0;
            // 120 knots to the north-east in a gentle turn.
            let place = [39.60 + t * 3.9e-4, -75.65 + t * 5.1e-4];
            frame_of(vec![
                moving_map(place, 10.0, 45.0 + 3.0 * t),
                windscreen(HALF, place, 1500.0, [45.0 + 3.0 * t, 2.0, 15.0]),
            ])
        };
        let start = Instant::now();
        maps.draw(start.elapsed(), &frame(0), scale)
            .expect("the maps draw");
        maps.draw(start.elapsed(), &frame(0), scale)
            .expect("the maps draw");
        report.push(format!("{name}: opened in {:.1?}", start.elapsed()));
        wait_for_tiles(
            &gpu,
            &mut maps,
            &frame(0),
            (start, Duration::from_secs(40), scale),
        );
        let mut times: [Vec<f64>; 2] = Default::default();
        for step in 1..=600 {
            let frame = frame(step);
            let before = Instant::now();
            maps.draw(start.elapsed(), &frame, scale)
                .expect("the maps draw");
            times[0].push(before.elapsed().as_secs_f64() * 1e3);
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("the GPU finishes");
            times[1].push(before.elapsed().as_secs_f64() * 1e3);
        }
        for (what, mut times) in ["recorded", "drawn"].into_iter().zip(times) {
            times.sort_by(f64::total_cmp);
            report.push(format!(
                "{name}: {what} in {:.1} ms, 95 % within {:.1} ms, all within {:.1} ms",
                times[300], times[570], times[599]
            ));
        }
    }
    let path = directory("SIM_GLASS_MAPS_OUT").join("frame-times.txt");
    std::fs::write(&path, report.join("\n")).expect("the figures are written");
}
