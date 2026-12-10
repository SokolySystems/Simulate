//! Slot attachment, readback, stamp, and probe accessors of [`TruthSceneMap`].

use glam::DVec3;
use maplibre::{
    background::BackgroundPlugin,
    celestial::{EcefDirection, TwilightBand},
    headless::{ViewSlotId, environment::HeadlessEnvironment, map::HeadlessMap},
    map::{RenderPlugin, TerrainPlugin},
    overlay::{OverlayPlugin, ProbeResults},
    plugin::Plugin,
    raster::{DefaultRasterTransferables, RasterPlugin},
    starfield::StarfieldPlugin,
    style::Style,
    terrain::transferables::DefaultDemTransferables,
    vector::{DefaultVectorTransferables, VectorPlugin},
};

use super::super::SharedMapRuntime;
use super::super::pixel_ratio::pixel_ratio_update;
use super::super::{DrapeBudgetPlugin, EARTH_POLAR_ELEVATIONS, PolarElevationsPlugin};
use super::TruthSceneMap;
use crate::{
    AtmosphereWeatherParams, CockpitDeviceTier, ConformalFrameStamp, MapAdapterError,
    RegionalWeatherMap, WaterWeatherParams,
    atmosphere::{
        AtmospherePlugin, SharedAtmosphereSlots, SharedRegionalWeather, SlotAtmosphereFrame,
    },
    google_3dtiles::{
        Google3dTilesPlugin, SharedSlotFrames, SharedTilesManager, SlotTilesFrame, slot_tiles_frame,
    },
    usd_pass::{SharedAircraftLibrary, SlotDraws, UsdScene3dPlugin},
    water::{OsmWaterPlugin, SharedWaterManager, SharedWaterSlotFrames, SlotWaterFrame},
    weather_pass::{SlotWeatherDraws, WeatherScene3dPlugin},
};

impl TruthSceneMap {
    /// Updates the ECEF solar direction driving globe daylight, twilight, and atmosphere.
    pub fn set_sun_direction_ecef(&mut self, sun_ecef: DVec3) -> Result<(), MapAdapterError> {
        let dir = EcefDirection::new(sun_ecef.x, sun_ecef.y, sun_ecef.z)
            .map_err(|source| MapAdapterError::Celestial { source })?;
        self.map.set_sun_direction(Some(dir));
        self.sun_ecef = sun_ecef;
        Ok(())
    }

    /// Updates the solar twilight elevation band and night-side floor brightness.
    pub fn set_twilight_band(&mut self, band: TwilightBand) {
        self.map.set_twilight_band(band);
    }

    /// Draws every slot at `ratio` physical pixels per logical pixel (Retina `2.0`).
    /// Non-finite ratios are ignored, others clamped to `0.5..=4.0`, and unchanged ratios
    /// not reapplied.
    pub fn set_pixel_ratio(&mut self, ratio: f64) {
        if let Some(applied) = pixel_ratio_update(self.pixel_ratio, ratio) {
            self.map.set_pixel_ratio(applied);
            self.pixel_ratio = Some(applied);
        }
    }

    /// Enables or disables atmospheric limb scattering behind the globe.
    ///
    /// MapLibre's own `TRANSLUCENT_PASS` atmosphere dome and solar/lunar overlays run after
    /// [`crate::ATMOSPHERE_SKY_PASS`] and [`crate::WEATHER_POST_PASS`], so they stay disabled
    /// while [`crate::ATMOSPHERE_SKY_PASS`] owns the atmospheric sky and restore cleanly for
    /// vacuum/space scenes when `enabled` is `false`.
    pub fn set_atmosphere(&mut self, enabled: bool) {
        self.atmosphere_enabled = enabled;
        self.map.set_atmosphere(false);
        self.sync_maplibre_celestial_overlay();
    }

    /// Sets volumetric cloud, haze, precipitation, and exposure weather parameters.
    pub fn set_atmosphere_weather(&mut self, weather: AtmosphereWeatherParams) {
        self.atmosphere_weather = weather.sanitized();
    }

    /// Uploads or clears a spatially varying regional weather / NEXRAD radar map.
    pub fn set_regional_weather_map(&mut self, map: Option<RegionalWeatherMap>) {
        if let Ok(mut slot) = self.regional_weather.try_borrow_mut() {
            *slot = map;
        }
    }

    /// Current volumetric cloud and atmospheric weather parameters.
    #[must_use]
    pub const fn atmosphere_weather(&self) -> AtmosphereWeatherParams {
        self.atmosphere_weather
    }

    /// Primary cockpit OTW [`ViewSlotId`].
    #[must_use]
    pub const fn otw_slot(&self) -> ViewSlotId {
        self.otw_slot
    }

    /// Optical / EVS sensor [`ViewSlotId`].
    #[must_use]
    pub const fn sensor_slot(&self) -> ViewSlotId {
        self.sensor_slot
    }

    /// Zero-copy [`wgpu::TextureView`] of any registered slot's color attachment.
    #[must_use]
    pub fn slot_color_view(&self, slot: ViewSlotId) -> Option<&wgpu::TextureView> {
        self.map.view_slot_color_view(slot)
    }

    /// Zero-copy [`wgpu::Texture`] of any registered slot's color attachment.
    #[must_use]
    pub fn slot_color_texture(&self, slot: ViewSlotId) -> Option<&wgpu::Texture> {
        self.map.view_slot_color_texture(slot)
    }

    /// Zero-copy [`wgpu::TextureView`] of any registered slot's `Depth32Float` attachment.
    #[must_use]
    pub fn slot_depth_view(&self, slot: ViewSlotId) -> Option<&wgpu::TextureView> {
        self.map.view_slot_depth_view(slot)
    }

    /// Zero-copy [`wgpu::Texture`] of any registered slot's `Depth32Float` attachment.
    #[must_use]
    pub fn slot_depth_texture(&self, slot: ViewSlotId) -> Option<&wgpu::Texture> {
        self.map.view_slot_depth_texture(slot)
    }

    /// Whether `slot` has allocated a persistent CPU `MAP_READ` staging buffer.
    #[must_use]
    pub fn slot_has_readback_buffer(&self, slot: ViewSlotId) -> Option<bool> {
        self.map.view_slot_has_readback_buffer(slot)
    }

    /// Lazily copies `slot`'s color attachment into tight RGBA8 bytes (`width * height * 4`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_slot_rgba(&self, slot: ViewSlotId) -> Result<Vec<u8>, MapAdapterError> {
        let texture =
            self.map
                .view_slot_color_texture(slot)
                .ok_or_else(|| MapAdapterError::Readback {
                    detail: format!("slot {slot:?} has no color attachment"),
                })?;
        let gpu = self.runtime.host_gpu();
        super::super::readback::read_texture_rgba_blocking(&gpu.device, &gpu.queue, texture)
    }

    /// Zero-copy [`wgpu::TextureView`] of the cockpit OTW color attachment.
    #[must_use]
    pub fn otw_color_view(&self) -> Option<&wgpu::TextureView> {
        self.map.view_slot_color_view(self.otw_slot)
    }

    /// Zero-copy [`wgpu::Texture`] of the cockpit OTW color attachment.
    #[must_use]
    pub fn otw_color_texture(&self) -> Option<&wgpu::Texture> {
        self.map.view_slot_color_texture(self.otw_slot)
    }

    /// Zero-copy [`wgpu::TextureView`] of the cockpit OTW reversed-Z `Depth32Float` attachment.
    #[must_use]
    pub fn otw_depth_view(&self) -> Option<&wgpu::TextureView> {
        self.map.view_slot_depth_view(self.otw_slot)
    }

    /// Zero-copy [`wgpu::TextureView`] of the optical sensor color attachment.
    #[must_use]
    pub fn sensor_color_view(&self) -> Option<&wgpu::TextureView> {
        self.map.view_slot_color_view(self.sensor_slot)
    }

    /// Zero-copy [`wgpu::Texture`] of the optical sensor color attachment.
    #[must_use]
    pub fn sensor_color_texture(&self) -> Option<&wgpu::Texture> {
        self.map.view_slot_color_texture(self.sensor_slot)
    }

    /// Zero-copy [`wgpu::TextureView`] of the sensor reversed-Z `Depth32Float` attachment.
    #[must_use]
    pub fn sensor_depth_view(&self) -> Option<&wgpu::TextureView> {
        self.map.view_slot_depth_view(self.sensor_slot)
    }

    /// Zero-copy [`wgpu::Texture`] of the sensor reversed-Z `Depth32Float` attachment.
    #[must_use]
    pub fn sensor_depth_texture(&self) -> Option<&wgpu::Texture> {
        self.map.view_slot_depth_texture(self.sensor_slot)
    }

    /// Whether the OTW slot has allocated a CPU `MAP_READ` staging buffer (`false` in zero-copy operation).
    #[must_use]
    pub fn otw_has_readback_buffer(&self) -> Option<bool> {
        self.map.view_slot_has_readback_buffer(self.otw_slot)
    }

    /// Whether the sensor slot has allocated a CPU `MAP_READ` staging buffer (`false` unless CPU readback is requested).
    #[must_use]
    pub fn sensor_has_readback_buffer(&self) -> Option<bool> {
        self.map.view_slot_has_readback_buffer(self.sensor_slot)
    }

    /// Latest [`ConformalFrameStamp`] rendered on the OTW slot.
    #[must_use]
    pub const fn last_otw_stamp(&self) -> Option<ConformalFrameStamp> {
        self.last_otw_stamp
    }

    /// Latest [`ConformalFrameStamp`] rendered on the sensor slot.
    #[must_use]
    pub const fn last_sensor_stamp(&self) -> Option<ConformalFrameStamp> {
        self.last_sensor_stamp
    }

    /// Whether background tile workers have delivered new arrivals or animated layers require redraw.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.map.needs_redraw()
            || self.google_3dtiles_active_or_fetching()
            || self
                .water_manager
                .try_borrow()
                .is_ok_and(|w| w.has_pending_work())
    }

    /// Configures the OpenMapTiles TileJSON URL for OTW-only OSM water polygon masking/rendering.
    pub fn set_water_tilejson_url(&mut self, url: Option<String>) {
        if let Ok(mut mgr) = self.water_manager.try_borrow_mut() {
            mgr.set_tilejson_url(url);
        }
    }

    /// Sets weather parameters driving sea state, wind waves, sky overcast, and haze on water.
    pub fn set_water_weather(&mut self, weather: WaterWeatherParams) {
        self.water_weather = weather.sanitized();
    }

    /// Current weather parameters driving the OTW water surface.
    #[must_use]
    pub const fn water_weather(&self) -> WaterWeatherParams {
        self.water_weather
    }

    pub(super) fn record_otw_slot(
        &self,
        records: &mut OtwSlotRecords,
        is_primary: bool,
        slot: ViewSlotId,
        size: [u32; 2],
        stamp: ConformalFrameStamp,
    ) {
        let google_active = self.tiles3d_manager.try_borrow().is_ok_and(|mgr| {
            matches!(
                mgr.status(),
                crate::GoogleTilesStatus::Active { drawn_tiles, .. } if drawn_tiles > 0
            ) || mgr.water_pruned_count() > 0
        });
        let tile_frame = slot_tiles_frame(
            stamp,
            size,
            self.pixel_ratio.unwrap_or(1.0),
            self.sun_ecef,
            self.moon_ecef,
            self.sun_visible_fraction,
            self.water_weather,
        );
        let water_frame = SlotWaterFrame {
            stamp,
            sun_enu: tile_frame.sun_enu,
            moon_enu: tile_frame.moon_enu,
            daylight: tile_frame.daylight,
            sun_visible_fraction: self.sun_visible_fraction,
            elapsed_s: records.elapsed_s,
            weather: self.water_weather,
            google_active,
        };
        if is_primary {
            records.primary_otw = Some(tile_frame);
            records.primary_water = Some(water_frame);
        }
        records.tile_slots.insert(slot, tile_frame);
        records.water_slots.insert(slot, water_frame);
    }

    pub(super) fn step_otw_scenery(&self, records: OtwSlotRecords) {
        if let Ok(mut atmo_slots) = self.atmosphere_slots.try_borrow_mut() {
            *atmo_slots = records.atmosphere_slots;
        }
        if let Some(wf) = records.primary_water
            && let Ok(mut water_mgr) = self.water_manager.try_borrow_mut()
        {
            water_mgr.step(&self.runtime, &wf);
            if let Some(otw_frame) = records.primary_otw
                && let Ok(mut tiles_mgr) = self.tiles3d_manager.try_borrow_mut()
            {
                tiles_mgr.step(&self.runtime, &otw_frame, water_mgr.mask());
            }
        } else if let Some(otw_frame) = records.primary_otw
            && let Ok(mut tiles_mgr) = self.tiles3d_manager.try_borrow_mut()
        {
            let empty_mask = crate::water::OsmWaterMask::default();
            tiles_mgr.step(&self.runtime, &otw_frame, &empty_mask);
        }
        if let Ok(mut shared_water) = self.water_slots.try_borrow_mut() {
            *shared_water = records.water_slots;
        }
        if let Ok(mut shared_slots) = self.tiles3d_slots.try_borrow_mut() {
            *shared_slots = records.tile_slots;
        }
    }

    /// Configures or disables the OTW-only Google Photorealistic 3D Tiles overlay.
    pub fn set_google_3dtiles(&mut self, config: Option<crate::GoogleTilesConfig>) {
        if let Ok(mut mgr) = self.tiles3d_manager.try_borrow_mut() {
            mgr.set_config(config);
        }
    }

    /// Current status and aggregated copyright attribution of the Google 3D Tiles streamer.
    #[must_use]
    pub fn google_3dtiles_status(&self) -> crate::GoogleTilesStatus {
        self.tiles3d_manager
            .try_borrow()
            .map_or(crate::GoogleTilesStatus::Disabled, |mgr| mgr.status())
    }

    #[cfg(test)]
    pub(crate) fn google_3dtiles_water_pruned_count(&self) -> usize {
        self.tiles3d_manager
            .try_borrow()
            .map_or(0, |mgr| mgr.water_pruned_count())
    }

    /// Foreground streaming progress for the Google 3D Tiles streamer, if configured.
    #[must_use]
    pub fn google_3dtiles_progress(&self) -> Option<crate::GoogleTilesProgress> {
        self.tiles3d_manager
            .try_borrow()
            .ok()
            .and_then(|mgr| mgr.progress())
    }

    /// Whether Google 3D Tiles currently has pending network fetches or resident drawn tiles.
    #[must_use]
    pub fn google_3dtiles_active_or_fetching(&self) -> bool {
        self.tiles3d_manager
            .try_borrow()
            .is_ok_and(|mgr| mgr.is_active_or_fetching())
    }

    #[cfg(test)]
    pub(crate) fn inject_google_3dtiles_test_glb(&mut self, glb_bytes: &[u8]) {
        if let Ok(decoded) = crate::google_3dtiles::decode_glb_for_test(glb_bytes)
            && let Ok(mut mgr) = self.tiles3d_manager.try_borrow_mut()
        {
            let cp = decoded.copyright.clone();
            mgr.inject_test_tile(decoded, cp);
        }
    }

    /// Takes the latest completed [`ProbeResults`] for any registered `slot`, if ready.
    pub fn take_slot_probe_results(
        &mut self,
        slot: ViewSlotId,
    ) -> Result<Option<ProbeResults>, MapAdapterError> {
        self.map
            .take_view_slot_depth_probe_results(slot)
            .map_err(|source| MapAdapterError::MultiView { source })
    }

    /// Takes the latest completed [`ProbeResults`] for the OTW slot, if ready.
    pub fn take_otw_probe_results(&mut self) -> Result<Option<ProbeResults>, MapAdapterError> {
        self.take_slot_probe_results(self.otw_slot)
    }

    /// Takes the latest completed [`ProbeResults`] for the sensor slot, if ready.
    pub fn take_sensor_probe_results(&mut self) -> Result<Option<ProbeResults>, MapAdapterError> {
        self.take_slot_probe_results(self.sensor_slot)
    }
}

pub(super) struct OtwSlotRecords {
    pub(super) elapsed_s: f32,
    pub(super) primary_otw: Option<SlotTilesFrame>,
    pub(super) primary_water: Option<SlotWaterFrame>,
    pub(super) tile_slots: std::collections::BTreeMap<ViewSlotId, SlotTilesFrame>,
    pub(super) water_slots: std::collections::BTreeMap<ViewSlotId, SlotWaterFrame>,
    pub(super) atmosphere_slots: std::collections::BTreeMap<ViewSlotId, SlotAtmosphereFrame>,
}

impl OtwSlotRecords {
    pub(super) fn new(elapsed_s: f32) -> Self {
        Self {
            elapsed_s,
            primary_otw: None,
            primary_water: None,
            tile_slots: std::collections::BTreeMap::new(),
            water_slots: std::collections::BTreeMap::new(),
            atmosphere_slots: std::collections::BTreeMap::new(),
        }
    }
}

pub(super) fn assemble_truth_map(
    runtime: &SharedMapRuntime,
    style: Style,
    tier: CockpitDeviceTier,
    plugins: Vec<Box<dyn Plugin<HeadlessEnvironment>>>,
) -> Result<HeadlessMap, MapAdapterError> {
    let settings = tier.truth_scene_settings(runtime.color_format());
    // Minimal 16x16 default head; actual rendering targets the registered ViewSlots.
    let (kernel, renderer) = runtime.create_renderer(16, 16, settings)?;
    let mut map = runtime
        .with_runtime_context(|| HeadlessMap::new(style, renderer, kernel, plugins))
        .map_err(|source| MapAdapterError::Assemble { source })?;
    map.set_available_memory(tier.available_memory_bytes());
    map.set_atmosphere(false);
    runtime.with_runtime_context(|| crate::scenery_loader::seed_sea_level_root_dem(&mut map))?;
    Ok(map)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn truth_plugins(
    tier: CockpitDeviceTier,
    aircraft_library: &SharedAircraftLibrary,
    aircraft_draws: &SlotDraws,
    weather_draws: &SlotWeatherDraws,
    tiles3d_manager: &SharedTilesManager,
    tiles3d_slots: &SharedSlotFrames,
    water_manager: &SharedWaterManager,
    water_slots: &SharedWaterSlotFrames,
    atmosphere_slots: &SharedAtmosphereSlots,
    regional_weather: &SharedRegionalWeather,
) -> Vec<Box<dyn Plugin<HeadlessEnvironment>>> {
    vec![
        Box::new(RenderPlugin),
        Box::new(StarfieldPlugin),
        Box::new(BackgroundPlugin),
        Box::new(RasterPlugin::<DefaultRasterTransferables>::default()),
        Box::new(VectorPlugin::<DefaultVectorTransferables>::default()),
        Box::new(TerrainPlugin::<DefaultDemTransferables>::default()),
        Box::new(PolarElevationsPlugin(EARTH_POLAR_ELEVATIONS)),
        Box::new(DrapeBudgetPlugin(tier.otw_drape_budget())),
        Box::new(OverlayPlugin),
        Box::new(UsdScene3dPlugin::new(
            aircraft_library,
            aircraft_draws,
            tier.shadow_map_size(),
        )),
        Box::new(WeatherScene3dPlugin::new(weather_draws)),
        Box::new(Google3dTilesPlugin::new(tiles3d_manager, tiles3d_slots)),
        Box::new(OsmWaterPlugin::new(water_manager, water_slots)),
        Box::new(AtmospherePlugin::new(atmosphere_slots, regional_weather)),
    ]
}
