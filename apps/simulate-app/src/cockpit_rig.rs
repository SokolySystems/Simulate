use sim_maplibre::HostGpu;
use sim_render::{Renderer, VectorScenePass, ViewportRect};
use sim_scenario::OperatorViewportMode;
use tracing::warn;

use crate::avionics::AvionicsRig;
use crate::error::AppSimError;
use crate::host_guidance::StandInPilotageHost;
use crate::map_rig::{
    AIRPORT_SURFACE_MAP, AvionicsPreset, MFD_CHART_MAP, MapLibreRig, PFD_SVS_MAP, ScenerySource,
};
use crate::supervisor_rig::SupervisorRig;
use crate::world_surface::WorldSurfaceHandle;

mod direct_avionics;
pub mod efb_chrome;
mod frame_state;
mod glass_panel;
mod google_3dtiles;
mod layout;
mod page_map;
mod panels_apart;
mod presentation;
mod safe_area;
mod sensor_demand;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod toggles;
mod touch_anchors;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod verify_shots;

#[cfg(any(target_arch = "wasm32", test))]
pub use direct_avionics::CockpitViewMode;
use layout::InstrumentDockStyle;
pub(crate) use presentation::{Performance, PresentationSettings};
#[cfg(any(target_arch = "wasm32", test))]
pub use safe_area::SafeAreaInsets;
pub(crate) use sensor_demand::SensorRenderPolicy;
#[cfg(any(target_arch = "wasm32", test))]
pub use touch_anchors::TouchAnchors;

/// Composite split-viewport cockpit orchestrating [`SupervisorRig`], [`MapLibreRig`],
/// [`AvionicsRig`], and the stand-in guidance host on one shared `wgpu::Device`.
pub struct CockpitRig {
    supervisor: SupervisorRig,
    presentation: presentation::Presentation,
    host: StandInPilotageHost,
    maps: Option<MapLibreRig>,
    avionics: AvionicsRig,
    device: wgpu::Device,
    surface_size: [u32; 2],
    pixel_ratio: f64,
    show_pfd: bool,
    show_hsi: bool,
    show_cockpit_interior: bool,
    show_conformal_hud: bool,
    cockpit_overlay_state: [bool; 3],
    hud_forward_overlay_state: [bool; 3],
    sources: layout::FlightSources,
    surface: WorldSurfaceHandle,
    page_map_px: Option<[u32; 2]>,
    /// The EFB frame the page's map last showed.
    page_map_shown: u64,
    /// Frozen draw state for comparing a still photograph at a known blade phase.
    #[cfg(test)]
    photo_pose: Option<sim_core::AirframeArticulation>,
    /// Whether a page's map is in sight, which the window's inset then gives way to.
    page_map_in_sight: bool,
    /// The size of the PFD and HSI when drawn apart from the window view, each on its own
    /// surface; `None` docks them over it.
    panels_apart: Option<[u32; 2]>,
    dock_style: InstrumentDockStyle,
    safe_area: safe_area::SafeAreaInsets,
    direct_avionics: bool,
    /// Whether this is a handheld's own cockpit, which the page's touch overlay lies over:
    /// the instruments form the left column, and the overlay folds the corner map.
    handheld: bool,
    allow_efb_solo: bool,
    google_tiles: Option<sim_maplibre::GoogleTilesConfig>,
    /// The panel of an aircraft with a glass one, in place of the PFD and HSI.
    glass: glass_panel::Fitting,
    pub(crate) airport_lighting: crate::airport_lighting_rig::AirportLightingRig,
}

impl CockpitRig {
    /// Builds the composite cockpit for either the full windowed cockpit (`page_view = false`)
    /// or a link's page view (`page_view = true`), which omits unused chart maps and auxiliary
    /// sensor view slots.
    pub fn from_renderer_for(
        renderer: &Renderer,
        hud_pass: VectorScenePass,
        surface: WorldSurfaceHandle,
        page_view: bool,
    ) -> Result<Self, AppSimError> {
        let enable_maps = renderer.backend() != wgpu::Backend::Gl;
        let host_gpu = HostGpu {
            instance: renderer.instance().clone(),
            adapter: renderer.adapter().clone(),
            device: renderer.device().clone(),
            queue: renderer.queue().clone(),
        };
        Self::new_with_gpu_and_role(
            host_gpu,
            renderer.surface_size(),
            enable_maps.then(ScenerySource::from_environment),
            hud_pass,
            surface,
            page_view,
        )
    }

    /// Builds a composite cockpit directly from `host_gpu` (used by both the windowed app and
    /// headless GPU integration tests); `scenery` of `None` runs without maps, and the HUD
    /// draws through `hud_pass`. The map rig configures and feeds `surface`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_with_gpu(
        host_gpu: HostGpu,
        initial_size: [u32; 2],
        scenery: Option<ScenerySource>,
        hud_pass: VectorScenePass,
        surface: WorldSurfaceHandle,
    ) -> Result<Self, AppSimError> {
        Self::new_with_gpu_and_role(host_gpu, initial_size, scenery, hud_pass, surface, false)
    }

    fn new_with_gpu_and_role(
        host_gpu: HostGpu,
        initial_size: [u32; 2],
        scenery: Option<ScenerySource>,
        hud_pass: VectorScenePass,
        surface: WorldSurfaceHandle,
        page_view: bool,
    ) -> Result<Self, AppSimError> {
        // On Web the compiled pass carries GpuReady's final adapter decision.
        // Don't reclassify a touch laptop if its viewport changed while the
        // two pipeline promises were pending. Native callers can supply any pass.
        let handheld = cfg!(target_arch = "wasm32") && hud_pass.sample_count() == 1;
        let avionics = AvionicsRig::new(&host_gpu.device, hud_pass)?;
        let device = host_gpu.device.clone();
        let preset = if page_view {
            AvionicsPreset::SyntheticVisionOnly
        } else if handheld {
            AvionicsPreset::NoMapGauges
        } else {
            AvionicsPreset::default()
        };
        let mut maps = scenery.as_ref().and_then(|source| {
            layout::try_build_maps(
                host_gpu,
                initial_size,
                source,
                preset,
                surface.clone(),
                page_view,
            )
        });
        if handheld
            && !page_view
            && let Some(rig) = maps.as_mut()
            && let Err(err) = rig.efb_command(crate::map_rig::EfbCommand::SetCollapsed(true))
        {
            warn!(%err, "collapsing EFB on handheld failed");
        }
        let mut supervisor = SupervisorRig::new()?;
        supervisor.set_vertical_datum(surface.vertical_datum());
        Ok(Self {
            supervisor,
            presentation: presentation::Presentation::for_display(handheld),
            host: StandInPilotageHost::new(),
            maps,
            avionics,
            device,
            surface_size: initial_size,
            pixel_ratio: 1.0,
            show_pfd: true,
            show_hsi: true,
            show_cockpit_interior: true,
            show_conformal_hud: false,
            cockpit_overlay_state: [true, true, false],
            hud_forward_overlay_state: [false, false, true],
            sources: layout::FlightSources::default(),
            surface,
            page_map_px: None,
            page_map_shown: 0,
            #[cfg(test)]
            photo_pose: None,
            page_map_in_sight: false,
            panels_apart: None,
            dock_style: if handheld && !page_view {
                InstrumentDockStyle::LeftRail
            } else {
                InstrumentDockStyle::BottomRow
            },
            safe_area: safe_area::SafeAreaInsets::NONE,
            direct_avionics: handheld,
            handheld: handheld && !page_view,
            allow_efb_solo: false,
            google_tiles: None,
            glass: glass_panel::Fitting::default(),
            airport_lighting: crate::airport_lighting_rig::AirportLightingRig::new(),
        })
    }

    /// Borrows [`SupervisorRig`].
    #[must_use]
    pub const fn supervisor(&self) -> &SupervisorRig {
        &self.supervisor
    }

    /// Mutably borrows [`SupervisorRig`].
    pub fn supervisor_mut(&mut self) -> &mut SupervisorRig {
        &mut self.supervisor
    }

    /// Borrows [`MapLibreRig`], when active on the current backend.
    #[must_use]
    pub const fn maps(&self) -> Option<&MapLibreRig> {
        self.maps.as_ref()
    }

    /// Mutably borrows [`MapLibreRig`], when active on the current backend.
    pub fn maps_mut(&mut self) -> Option<&mut MapLibreRig> {
        self.maps.as_mut()
    }

    /// Borrows [`AvionicsRig`].
    #[cfg(test)]
    #[must_use]
    pub const fn avionics(&self) -> &AvionicsRig {
        &self.avionics
    }

    /// The stand-in guidance host's rewind/reset generation.
    #[must_use]
    pub const fn guidance_epoch(&self) -> u32 {
        self.host.source_epoch()
    }

    /// Draws every map at the window's `scale_factor` physical pixels per logical pixel.
    pub fn set_pixel_ratio(&mut self, scale_factor: f64) {
        self.pixel_ratio = scale_factor;
        if let Some(maps) = self.maps.as_mut() {
            maps.set_pixel_ratio(scale_factor);
        }
    }

    /// Rebuilds the physical scene and instrument maps on `host_gpu` with tiles from
    /// `source` (`None` runs without maps), keeping the avionics preset, pixel ratio, and
    /// the EFB's chosen airport.
    pub fn rebuild_maps(&mut self, host_gpu: HostGpu, source: Option<&ScenerySource>) {
        let preset = self
            .maps
            .as_ref()
            .map_or_else(AvionicsPreset::default, MapLibreRig::preset);
        let efb_airport = self.maps.as_ref().and_then(MapLibreRig::efb_airport);
        self.presentation.invalidate_window();
        self.maps = None;
        if let Some(panel) = self.glass.panel_mut() {
            panel.drop_maps();
        }
        let page_view = self.panels_apart.is_some();
        self.maps = source.and_then(|source| {
            layout::try_build_maps(
                host_gpu,
                self.surface_size,
                source,
                preset,
                self.surface.clone(),
                page_view,
            )
        });
        // Without a rig nothing streams live tiles, so the ground falls back offline.
        if self.maps.is_none()
            && let Err(error) = self.surface.configure(&ScenerySource::Catalog)
        {
            warn!(%error, "offline ground unavailable; keeping the previous surface");
        }
        if let Some(maps) = self.maps.as_mut() {
            maps.set_efb_airport(efb_airport);
        }
        self.sync_google_3dtiles(source);
        self.supervisor
            .set_vertical_datum(self.surface.vertical_datum());
        let ratio = self.pixel_ratio;
        self.set_pixel_ratio(ratio);
    }

    /// Switches to the next avionics preset, rebuilding its instrument maps.
    pub fn cycle_avionics_preset(&mut self) -> Result<Option<AvionicsPreset>, AppSimError> {
        let Some(maps) = self.maps.as_mut() else {
            return Ok(None);
        };
        let next = maps.preset().next();
        maps.set_preset(next)?;
        Ok(Some(next))
    }

    /// Selects `preset`, rebuilding its instrument maps.
    pub fn set_avionics_preset(&mut self, preset: AvionicsPreset) -> Result<(), AppSimError> {
        if let Some(maps) = self.maps.as_mut() {
            maps.set_preset(preset)?;
        }
        Ok(())
    }

    /// Marks the MFD `Map2D` chart dirty for an immediate redraw on scenario/airport switch.
    pub fn invalidate_chart(&mut self) {
        if let Some(maps) = self.maps.as_mut() {
            maps.invalidate_charts();
        }
    }

    /// Whether background `maplibre` tile workers have new arrivals waiting to be drawn.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn maps_need_redraw(&self) -> bool {
        self.maps.as_ref().is_some_and(MapLibreRig::needs_redraw)
    }

    /// Where the full-window view goes: a sensor's picture keeps its own proportions between
    /// dark bars, every other view fills the window.
    pub(super) fn full_window_rect(&self) -> ViewportRect {
        let sensor = self
            .maps
            .as_ref()
            .filter(|_| self.supervisor.viewport_mode() == OperatorViewportMode::SensorAperture);
        sensor.map_or(ViewportRect::FULL, |maps| {
            let truth = maps.truth();
            truth.outside_view_height_norm().map_or_else(
                || fitted_rect(truth.sensor_size(), self.surface_size),
                |height| ViewportRect {
                    height,
                    ..ViewportRect::FULL
                },
            )
        })
    }

    /// Color view behind full-window viewports (world OTW or airport chart).
    pub(super) fn full_window_map_view(&self) -> Option<&wgpu::TextureView> {
        let maps = self.maps.as_ref()?;
        match self.supervisor.viewport_mode() {
            OperatorViewportMode::Cockpit
            | OperatorViewportMode::HudForward
            | OperatorViewportMode::Chase
            | OperatorViewportMode::VolumetricScene => maps.truth().otw_color_view(),
            OperatorViewportMode::SensorAperture => maps.truth().sensor_color_view(),
            OperatorViewportMode::ChartMap => maps
                .instrument_view(AIRPORT_SURFACE_MAP)
                .or_else(|| maps.instrument_view(MFD_CHART_MAP)),
        }
    }
}

/// The largest centred part of a `window` that shows a `picture` undistorted (`px`).
fn fitted_rect(picture: [u32; 2], window: [u32; 2]) -> ViewportRect {
    let aspect = |[w, h]: [u32; 2]| w.max(1) as f32 / h.max(1) as f32;
    let ratio = aspect(picture) / aspect(window);
    let (width, height) = (ratio.min(1.0), (1.0 / ratio).min(1.0));
    ViewportRect {
        x: 0.5 * (1.0 - width),
        y: 0.5 * (1.0 - height),
        width,
        height,
    }
}
