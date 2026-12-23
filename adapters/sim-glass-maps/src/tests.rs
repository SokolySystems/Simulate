//! Drawing display units' maps over tiles made up on the spot, whose every mark has a known
//! place.

mod ahead;
mod archive;
mod charts;
mod from_above;
mod lifecycle;
mod on_a_unit;
mod pictures;
#[path = "../../sim-glass-view/src/tests/readback.rs"]
mod readback;
mod world;

use std::time::Duration;

use maplibre::io::resource_loader::SharedLoader;
use sim_glass::{
    ConformalView, MapContent, MapDetail, MapProjection, MapView, Rect, Sheet, TopDownView,
    UnitFrame,
};
use sim_maplibre::{CockpitDeviceTier, HostGpu, SharedMapRuntime};
use sim_render::HeadlessGpu;

use crate::{GlassMaps, MapSources};

/// Most frames a map is given to settle.
const FRAMES: u32 = 4_000;

pub(super) fn gpu() -> HeadlessGpu {
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    pollster::block_on(HeadlessGpu::new()).expect("a GPU")
}

pub(super) fn host(gpu: &HeadlessGpu) -> HostGpu {
    HostGpu {
        instance: gpu.instance.clone(),
        adapter: gpu.adapter.clone(),
        device: gpu.device.clone(),
        queue: gpu.queue.clone(),
    }
}

pub(super) fn engine(gpu: &HeadlessGpu, loader: SharedLoader) -> SharedMapRuntime {
    SharedMapRuntime::new(
        host(gpu),
        CockpitDeviceTier::Desktop,
        wgpu::TextureFormat::Rgba8Unorm,
        Some(loader),
    )
    .expect("a map engine")
}

pub(super) fn maps(gpu: &HeadlessGpu, loader: SharedLoader, sources: MapSources) -> GlassMaps {
    GlassMaps::new(engine(gpu, loader), sources).expect("maps")
}

pub(super) fn frame_of(maps: Vec<MapView>) -> UnitFrame {
    UnitFrame {
        size: [1280, 800],
        brightness: 1.0,
        sheets: [
            Sheet {
                maps,
                scenes: Vec::new(),
            },
            Sheet::default(),
        ],
    }
}

pub(super) fn above(rect: Rect, projection: MapProjection, detail: MapDetail) -> MapView {
    MapView {
        id: "above".to_owned(),
        rect,
        content: MapContent::TopDown(TopDownView { projection, detail }),
    }
}

pub(super) fn ahead(rect: Rect, view: ConformalView) -> MapView {
    MapView {
        id: "ahead".to_owned(),
        rect,
        content: MapContent::Conformal(view),
    }
}

/// Draws `frame` until every map has all it needs, and returns the clock.
pub(super) fn settle(gpu: &HeadlessGpu, maps: &mut GlassMaps, frame: &UnitFrame) -> Duration {
    settle_at(gpu, maps, frame, 1.0)
}

/// The same on a screen of `scale` pixels a pixel.
pub(super) fn settle_at(
    gpu: &HeadlessGpu,
    maps: &mut GlassMaps,
    frame: &UnitFrame,
    scale: f64,
) -> Duration {
    let mut now = Duration::from_millis(16);
    for _ in 0..FRAMES {
        maps.draw(now, frame, scale).expect("the maps draw");
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the GPU finishes");
        if maps.settled() {
            return now;
        }
        now += Duration::from_millis(16);
    }
    panic!("the maps still wait for tiles after {FRAMES} frames");
}

/// A map's picture on the CPU.
pub(super) struct Picture {
    pub(super) width: usize,
    pub(super) height: usize,
    rgba: Vec<u8>,
}

impl Picture {
    pub(super) fn of(maps: &GlassMaps, id: &str, rect: Rect) -> Self {
        let rgba = maps
            .read_rgba_blocking(id)
            .expect("the map exists")
            .expect("it reads back");
        let (width, height) = (rect.w.round() as usize, rect.h.round() as usize);
        assert_eq!(rgba.len(), width * height * 4);
        Self {
            width,
            height,
            rgba,
        }
    }

    pub(super) fn at(&self, x: usize, y: usize) -> [f64; 3] {
        let at = (y * self.width + x) * 4;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2]].map(f64::from)
    }

    /// The centre of the marks' colour within `reach` pixels of `about`, weighing each
    /// pixel by `weight`; a pixel's own centre is half a pixel into it.
    pub(super) fn centre_of(
        &self,
        about: [f64; 2],
        reach: f64,
        weight: impl Fn([f64; 3]) -> f64,
    ) -> Option<[f64; 2]> {
        let (mut sum, mut total) = ([0.0, 0.0], 0.0);
        for y in 0..self.height {
            for x in 0..self.width {
                let at = [x as f64 + 0.5, y as f64 + 0.5];
                if (at[0] - about[0]).abs() > reach || (at[1] - about[1]).abs() > reach {
                    continue;
                }
                let w = weight(self.at(x, y));
                sum = [sum[0] + w * at[0], sum[1] + w * at[1]];
                total += w;
            }
        }
        // A colour all over the window marks nothing, and its centre is always `about`.
        let window = 4.0 * reach * reach;
        (3.0..window / 4.0)
            .contains(&total)
            .then(|| sum.map(|s| s / total))
    }
}
