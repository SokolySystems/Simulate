//! The maps of a display unit.

use std::time::Duration;

use sim_glass::{MapView, UnitFrame};
use sim_glass_view::MapPicture;
use sim_maplibre::SharedMapRuntime;
use web_time::Instant;

use crate::{
    GlassMapError, MapSources, Pacing, attribution,
    surface::{Common, Map},
    vectors::Vectors,
};

/// Draws the maps that display units ask for, each into a texture of its own.
///
/// ```no_run
/// use std::time::Duration;
///
/// use sim_glass::UnitFrame;
/// use sim_glass_maps::{GlassMapError, GlassMaps, MapSources};
/// use sim_maplibre::{CockpitDeviceTier, HostGpu, HybridTileLoader, SharedMapRuntime};
///
/// fn maps(gpu: HostGpu) -> Result<GlassMaps, Box<dyn std::error::Error>> {
///     let sources = MapSources::real_world();
///     let loader = HybridTileLoader::new(None, Some("tile-cache".into()))
///         .with_ocean_drape(sources.endpoints.vector_tilejson.clone());
///     let engine = SharedMapRuntime::new(
///         gpu,
///         CockpitDeviceTier::Desktop,
///         wgpu::TextureFormat::Rgba8Unorm,
///         Some(loader.into_shared_loader()),
///     )?;
///     Ok(GlassMaps::new(engine, sources)?)
/// }
///
/// fn each_frame(maps: &mut GlassMaps, clock: Duration, frame: &UnitFrame) {
///     if let Err(error) = maps.draw(clock, frame, 1.0) {
///         tracing_or_log(error);
///     }
///     let pictures = maps.pictures();
///     // unit_view.encode(&device, &queue, &mut encoder, frame, &pictures)
///     # let _shown = pictures.len();
/// }
/// # fn tracing_or_log(_error: GlassMapError) {}
/// ```
pub struct GlassMaps {
    runtime: SharedMapRuntime,
    sources: MapSources,
    pacing: Pacing,
    vectors: Vectors,
    maps: Vec<(String, Map)>,
    /// When a frame was last drawn.
    frame_at: Duration,
}

impl GlassMaps {
    /// Maps drawn by `runtime`'s engine from `sources`, which the runtime's loader must be
    /// able to fetch. The runtime must draw into a plain `unorm` format.
    pub fn new(runtime: SharedMapRuntime, sources: MapSources) -> Result<Self, GlassMapError> {
        let format = runtime.color_format();
        if format.is_srgb() {
            return Err(GlassMapError::ColourFormat { format });
        }
        let vectors = Vectors::new(sources.endpoints.vector_tilejson.clone());
        Ok(Self {
            runtime,
            sources,
            pacing: Pacing::default(),
            vectors,
            maps: Vec::new(),
            frame_at: Duration::ZERO,
        })
    }

    /// The same maps, drawn as often as `pacing` says.
    #[must_use]
    pub const fn with_pacing(mut self, pacing: Pacing) -> Self {
        self.pacing = pacing;
        self
    }

    /// Draws the maps `frame` asks for, at `scale` physical pixels for each pixel of the
    /// frame, and submits them to the GPU. `now` is any clock that does not run backwards.
    ///
    /// It never waits for a tile: a map shows what has arrived. When the time allowed in
    /// [`Pacing::budget`] runs out, the maps left over keep their last picture. A map that
    /// fails keeps its last picture too; the others are drawn, and the first failure is
    /// returned.
    pub fn draw(
        &mut self,
        now: Duration,
        frame: &UnitFrame,
        scale: f64,
    ) -> Result<(), GlassMapError> {
        self.vectors.poll(&self.runtime, now);
        self.frame_at = now;
        let keep = self.pacing.keep;
        self.maps
            .retain(|(_, map)| now.saturating_sub(map.asked_at()) <= keep);
        let started = Instant::now();
        let mut failure = None;
        for (turn, view) in self.stalest_first(frame, now).into_iter().enumerate() {
            if turn > 0 && started.elapsed() >= self.pacing.budget {
                break;
            }
            if let Err(error) = self.draw_one(view, now, scale) {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// The pictures of every map drawn so far, for [`sim_glass_view::UnitView::encode`].
    #[must_use]
    pub fn pictures(&self) -> Vec<MapPicture<'_>> {
        self.maps
            .iter()
            .filter(|(_, map)| map.drawn_at().is_some())
            .filter_map(|(id, map)| {
                let view = map.surface().color_view()?;
                Some(MapPicture { id, view })
            })
            .collect()
    }

    /// Whether every map shows all it is going to for the frame last drawn. While it does
    /// not, tiles are on their way and drawing the same frame again improves it.
    #[must_use]
    pub fn settled(&self) -> bool {
        !self.vectors.awaited() && self.maps.iter().all(|(_, map)| map.settled())
    }

    /// The credits to show wherever the maps are shown. That of the published charts is
    /// among them while the frame last drawn shows one, so ask again after each frame.
    #[must_use]
    pub fn attribution(&self) -> Vec<&'static str> {
        let chart_shown = self
            .maps
            .iter()
            .filter(|(_, map)| map.asked_at() == self.frame_at)
            .filter_map(|(_, map)| map.chart())
            .any(|chart| self.sources.charts.get(chart).is_some());
        attribution::credits(&self.sources, chart_shown)
    }

    /// The last picture of the map named `id`, as tightly packed RGBA rows, top first.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba_blocking(&self, id: &str) -> Option<Result<Vec<u8>, GlassMapError>> {
        let (_, map) = self.maps.iter().find(|(name, _)| name == id)?;
        Some(
            map.surface()
                .read_rgba()
                .map_err(|source| GlassMapError::Engine {
                    id: id.to_owned(),
                    source,
                }),
        )
    }

    /// Notes the maps `frame` asks for and returns their views, those longest without a new
    /// picture first.
    fn stalest_first<'a>(&mut self, frame: &'a UnitFrame, now: Duration) -> Vec<&'a MapView> {
        let mut views: Vec<_> = frame
            .maps()
            .map(|view| {
                let held = self.maps.iter().position(|(id, _)| *id == view.id);
                let drawn_at = held.and_then(|index| {
                    let (_, map) = self.maps.get_mut(index)?;
                    if map.asked(view, now) {
                        return map.drawn_at();
                    }
                    // The name now stands for a map of another kind.
                    self.maps.remove(index);
                    None
                });
                (drawn_at, view)
            })
            .collect();
        views.sort_by_key(|(drawn_at, _)| *drawn_at);
        views.into_iter().map(|(_, view)| view).collect()
    }

    fn draw_one(&mut self, view: &MapView, now: Duration, scale: f64) -> Result<(), GlassMapError> {
        let common = Common {
            runtime: &self.runtime,
            sources: &self.sources,
            pacing: &self.pacing,
            scale,
            vectors: self.vectors.ready(),
            now,
        };
        if let Some((_, map)) = self.maps.iter_mut().find(|(id, _)| *id == view.id) {
            return map.draw(view, common);
        }
        let mut map = Map::new(view, common)?;
        map.draw(view, common)?;
        self.maps.push((view.id.clone(), map));
        Ok(())
    }
}
