//! Simulator-only `TruthSceneMap`: OTW cockpit camera, optional stereo companion, 30 Hz
//! optical/EVS sensor slot, and N dynamically registered virtual camera slots.
//!
//! Every slot shows only the physical scene: imagery on terrain and OpenUSD aircraft.
//! Symbology belongs to instrument maps, never to what a camera sees.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use glam::DVec3;
use maplibre::{
    headless::{
        MultiViewFrame, SlotView, ViewSlotConfig, ViewSlotEntry, ViewSlotId, map::HeadlessMap,
    },
    style::Style,
};
use sim_scenery::CatalogScenery;

use super::{SharedMapRuntime, validate_size};
pub use crate::usd_pass::AircraftInstance;
use crate::{
    AtmosphereWeatherParams, ConformalFrameStamp, DynamicEntity3D, MapAdapterError, SlotCameraRole,
    UsdAircraftAsset, WaterWeatherParams,
    atmosphere::{SharedAtmosphereSlots, SharedRegionalWeather},
    google_3dtiles::{Google3dTilesManager, SharedSlotFrames, SharedTilesManager},
    supply_catalog_dem_synchronously,
    usd_pass::{
        AircraftLibrary, AircraftSlotView, PolarSkiwayKey, SharedAircraftLibrary, SkyLight,
        SlotDraws, SlotScene, ownship_shadow, pack_slot_draws, sun_in_anchor_enu,
    },
    water::{OsmWaterManager, SharedWaterManager, SharedWaterSlotFrames},
    weather_pass::SlotWeatherDraws,
};

mod atmosphere;
mod celestial;
mod dials;
mod display_only;
mod frame_times;
mod ground;
mod operator_view;
mod ownship;
mod slots;
#[cfg(test)]
mod tests;
mod views;
mod weather;

pub use celestial::{
    CelestialDisc, CelestialEarthShadow, CelestialSkyInput, CelestialStar, CelestialTwilight,
};
pub use frame_times::SceneSpan;
pub use slots::TruthSlotMask;

/// Viewport and overscan settings for [`TruthSceneMap`].
#[derive(Clone, Copy, Debug)]
pub struct TruthSceneConfig {
    /// Cockpit Out-the-Window (`OTW`) physical pixel dimensions `[width, height]`.
    pub otw_size: [u32; 2],
    /// Whether to register a companion stereo right-eye OTW slot (`CoveringPolicy::StereoReuse`).
    pub stereo_otw: bool,
    /// Whether the OTW slot resolves a 1× `Depth32Float` readout texture.
    pub otw_depth_readout: bool,
    /// Offscreen optical / EVS sensor physical pixel dimensions `[width, height]`.
    pub sensor_size: [u32; 2],
    /// Frustum tangent overscan (`>= 1.0`) for external-eye tile prefetch.
    pub request_overscan: f64,
}

impl Default for TruthSceneConfig {
    fn default() -> Self {
        Self {
            otw_size: [1280, 720],
            stereo_otw: false,
            otw_depth_readout: true,
            sensor_size: [800, 600],
            request_overscan: 1.22,
        }
    }
}

/// Per-frame inputs driving [`TruthSceneMap::render_frame`].
#[derive(Clone, Copy, Debug)]
pub struct TruthSceneFrame<'a> {
    /// Simulation frame timestamp for tile motion prefetch and animated paint properties.
    pub timestamp: Duration,
    /// Primary cockpit OTW camera stamp; when `None`, the OTW and stereo slots are skipped.
    pub otw_stamp: Option<ConformalFrameStamp>,
    /// Optional right-eye stereo OTW camera stamp (when `stereo_otw` is enabled).
    pub stereo_right_stamp: Option<ConformalFrameStamp>,
    /// Optional 30 Hz optical / EVS sensor camera stamp; when `None`, the sensor slot is
    /// skipped this frame (`0.0 ms` GPU) without evicting its tiles or drapes.
    pub sensor_stamp: Option<ConformalFrameStamp>,
    /// Additional virtual camera slots (`TowerPtz`, `ThresholdFinal`, wing/chase, multi-camera
    /// array) active on this frame. Registered virtual camera slots omitted here incur `0.0 ms`
    /// GPU cost without evicting resident tiles.
    pub extra_camera_slots: &'a [(ViewSlotId, ConformalFrameStamp)],
    /// Truth-world dynamic entities, answered by line-of-sight depth probes only.
    pub entities: &'a [DynamicEntity3D],
    /// OpenUSD aircraft drawn in 3D (ownship and traffic).
    pub aircraft: &'a [AircraftInstance],
    /// Which ownship parts each slot sees; slots not listed see the whole airframe.
    pub ownship_camera_roles: &'a [(ViewSlotId, SlotCameraRole)],
    /// Optional polar runway (`|lat| > 85.05°`) rendered as a 3D groomed snow skiway.
    pub polar_runway: Option<&'a sim_scenery::LandingRunwayGeometry>,
}

impl TruthSceneFrame<'_> {
    /// What the camera of `slot` sees of the ownship.
    fn camera_role(&self, slot: ViewSlotId) -> SlotCameraRole {
        self.ownship_camera_roles
            .iter()
            .find(|(role_slot, _)| *role_slot == slot)
            .map_or(SlotCameraRole::External, |(_, role)| *role)
    }
}

/// Simulator-only `HeadlessMap` world serving OTW, synthetic optical sensors, and virtual cameras.
pub struct TruthSceneMap {
    runtime: SharedMapRuntime,
    map: HeadlessMap,
    otw_slot: ViewSlotId,
    otw_right_slot: Option<ViewSlotId>,
    sensor_slot: ViewSlotId,
    otw_size: [u32; 2],
    sensor_size: [u32; 2],
    operator_view: operator_view::OperatorView,
    extra_slots: BTreeMap<ViewSlotId, [u32; 2]>,
    request_overscan: f64,
    last_otw_stamp: Option<ConformalFrameStamp>,
    panel_eye: Option<dials::PanelEye>,
    dial_layer: Option<crate::usd_pass::DialLayer>,
    last_sensor_stamp: Option<ConformalFrameStamp>,
    aircraft_library: SharedAircraftLibrary,
    aircraft_draws: SlotDraws,
    weather_draws: SlotWeatherDraws,
    weather: sim_render::WeatherRenderFrame,
    weather_runway: Option<sim_scenery::LandingRunwayGeometry>,
    light_profile: Option<crate::weather_pass::runway_lights::LightProfile>,
    weather_runway_levels: Option<sim_scenery::RunwayLightGroupLevels>,
    tiles3d_manager: SharedTilesManager,
    tiles3d_slots: SharedSlotFrames,
    water_manager: SharedWaterManager,
    water_slots: SharedWaterSlotFrames,
    water_weather: WaterWeatherParams,
    atmosphere_slots: SharedAtmosphereSlots,
    regional_weather: SharedRegionalWeather,
    atmosphere_weather: AtmosphereWeatherParams,
    atmosphere_enabled: bool,
    celestial_overlay: celestial::CelestialOverlayCache,
    prev_slot_stamps: BTreeMap<ViewSlotId, ConformalFrameStamp>,
    display_only_slots: BTreeSet<ViewSlotId>,
    sun_ecef: DVec3,
    moon_ecef: Option<DVec3>,
    sun_visible_fraction: f32,
    shutter_s: f64,
    hide_cockpit_controls: bool,
    pixel_ratio: Option<f64>,
}

impl TruthSceneMap {
    /// Assembles a `TruthSceneMap` sharing `runtime`'s GPU, pipelines, and static tile cache.
    /// `aircraft_asset` draws every traffic aircraft and ownship while
    /// [`Self::ownship_visual`] is [`crate::OwnshipVisualKind::C172`].
    pub fn new(
        runtime: &SharedMapRuntime,
        style: Style,
        config: TruthSceneConfig,
        aircraft_asset: Arc<UsdAircraftAsset>,
    ) -> Result<Self, MapAdapterError> {
        let tier = runtime.device_tier();
        let aircraft_draws: SlotDraws = Rc::new(RefCell::new(BTreeMap::new()));
        let weather_draws: SlotWeatherDraws = Rc::new(RefCell::new(BTreeMap::new()));
        let aircraft_library = Rc::new(RefCell::new(AircraftLibrary::new(aircraft_asset)));
        let tiles3d_manager: SharedTilesManager =
            Rc::new(RefCell::new(Google3dTilesManager::new()));
        let tiles3d_slots: SharedSlotFrames = Rc::new(RefCell::new(BTreeMap::new()));
        let water_manager: SharedWaterManager = Rc::new(RefCell::new(OsmWaterManager::new(None)));
        let water_slots: SharedWaterSlotFrames = Rc::new(RefCell::new(BTreeMap::new()));
        let atmosphere_slots: SharedAtmosphereSlots = Rc::new(RefCell::new(BTreeMap::new()));
        let regional_weather: SharedRegionalWeather = Rc::new(RefCell::new(None));
        let plugins = views::truth_plugins(
            tier,
            &aircraft_library,
            &aircraft_draws,
            &weather_draws,
            &tiles3d_manager,
            &tiles3d_slots,
            &water_manager,
            &water_slots,
            &atmosphere_slots,
            &regional_weather,
        );
        let mut map = views::assemble_truth_map(runtime, style, tier, plugins)?;
        let (otw_slot, otw_right_slot, sensor_slot) = slots::register_core_slots(
            &mut map,
            config.otw_size,
            config.sensor_size,
            config.stereo_otw,
            config.otw_depth_readout,
        )?;

        Ok(Self {
            runtime: runtime.clone(),
            map,
            otw_slot,
            otw_right_slot,
            sensor_slot,
            otw_size: config.otw_size,
            sensor_size: config.sensor_size,
            operator_view: operator_view::OperatorView::hidden(config.sensor_size),
            extra_slots: BTreeMap::new(),
            request_overscan: config.request_overscan.max(1.0),
            last_otw_stamp: None,
            panel_eye: None,
            dial_layer: None,
            last_sensor_stamp: None,
            aircraft_library,
            aircraft_draws,
            weather_draws,
            weather: sim_render::WeatherRenderFrame::CLEAR,
            weather_runway: None,
            light_profile: None,
            weather_runway_levels: None,
            tiles3d_manager,
            tiles3d_slots,
            water_manager,
            water_slots,
            water_weather: WaterWeatherParams::default(),
            atmosphere_slots,
            regional_weather,
            atmosphere_weather: AtmosphereWeatherParams::default(),
            atmosphere_enabled: true,
            celestial_overlay: celestial::CelestialOverlayCache::default(),
            prev_slot_stamps: BTreeMap::new(),
            display_only_slots: BTreeSet::new(),
            sun_ecef: DVec3::Z,
            moon_ecef: None,
            sun_visible_fraction: 1.0,
            shutter_s: UsdAircraftAsset::DISPLAY_SHUTTER_S,
            hide_cockpit_controls: false,
            pixel_ratio: None,
        })
    }

    /// Registers an additional virtual camera [`ViewSlotId`] sharing the `TruthScene` tile world.
    pub fn register_virtual_camera(
        &mut self,
        width: u32,
        height: u32,
        depth_readout: bool,
    ) -> Result<ViewSlotId, MapAdapterError> {
        let phys = validate_size(width, height)?;
        let slot = self.map.register_view_slot(ViewSlotConfig {
            size: phys,
            depth_readout,
        });
        self.extra_slots.insert(slot, [width, height]);
        Ok(slot)
    }

    /// Resizes a registered virtual camera [`ViewSlotId`]; zero dimensions are ignored.
    pub fn resize_virtual_camera(
        &mut self,
        slot: ViewSlotId,
        width: u32,
        height: u32,
    ) -> Result<(), MapAdapterError> {
        if width == 0
            || height == 0
            || self.extra_slots.get(&slot).copied() == Some([width, height])
        {
            return Ok(());
        }
        let phys = validate_size(width, height)?;
        self.map
            .resize_view_slot(slot, phys)
            .map_err(|source| MapAdapterError::MultiView { source })?;
        if let Some(dim) = self.extra_slots.get_mut(&slot) {
            *dim = [width, height];
        }
        Ok(())
    }

    /// Unregisters a virtual camera [`ViewSlotId`] and releases its GPU attachments.
    pub fn remove_virtual_camera(&mut self, slot: ViewSlotId) -> bool {
        self.extra_slots.remove(&slot);
        self.map.remove_view_slot(slot)
    }

    /// Physical `[width, height]` pixel dimensions of a registered virtual camera slot.
    #[must_use]
    pub fn virtual_camera_size(&self, slot: ViewSlotId) -> Option<[u32; 2]> {
        self.extra_slots.get(&slot).copied()
    }

    /// Synchronously populates resident DEM tiles from `scenery` for Frame-1 determinism.
    pub fn supply_dem_synchronously(
        &mut self,
        scenery: &CatalogScenery,
    ) -> Result<usize, MapAdapterError> {
        self.runtime
            .with_runtime_context(|| supply_catalog_dem_synchronously(&mut self.map, scenery))
    }

    /// Synchronously populates resident orthoimagery tiles from `scenery` for Frame-1 determinism.
    pub fn supply_ortho_synchronously(
        &mut self,
        scenery: &CatalogScenery,
    ) -> Result<usize, MapAdapterError> {
        self.runtime.with_runtime_context(|| {
            crate::supply_catalog_ortho_synchronously(&mut self.map, scenery, "ortho")
        })
    }

    /// Physical `[width, height]` pixel dimensions of the primary OTW slot.
    #[must_use]
    pub const fn otw_size(&self) -> [u32; 2] {
        self.otw_size
    }

    /// Physical `[width, height]` pixel dimensions of the offscreen sensor slot.
    #[must_use]
    pub const fn sensor_size(&self) -> [u32; 2] {
        self.sensor_size
    }

    /// Resizes the primary OTW slot (and stereo companion slot when enabled).
    pub fn resize_otw(&mut self, width: u32, height: u32) -> Result<(), MapAdapterError> {
        if width == 0 || height == 0 || self.otw_size == [width, height] {
            return Ok(());
        }
        let phys = validate_size(width, height)?;
        self.map
            .resize_view_slot(self.otw_slot, phys)
            .map_err(|source| MapAdapterError::MultiView { source })?;
        if let Some(right_slot) = self.otw_right_slot {
            self.map
                .resize_view_slot(right_slot, phys)
                .map_err(|source| MapAdapterError::MultiView { source })?;
        }
        self.otw_size = [width, height];
        self.last_otw_stamp = None;
        self.panel_eye = None;
        self.dial_layer = None;
        Ok(())
    }

    /// Renders every active truth viewport ([`TruthSlotMask::BOTH`]) in one [`MultiViewFrame`].
    pub fn render_frame(&mut self, frame: TruthSceneFrame<'_>) -> Result<(), MapAdapterError> {
        self.render_frame_slots(frame, TruthSlotMask::BOTH)
    }

    /// Renders the built-in slots `mask` allows (and every listed extra camera slot) in one
    /// [`MultiViewFrame`]. Masked-out slots are not stepped, so their tiles stay resident.
    pub fn render_frame_slots(
        &mut self,
        frame: TruthSceneFrame<'_>,
        mask: TruthSlotMask,
    ) -> Result<(), MapAdapterError> {
        let plan = slots::plan_slots(
            mask,
            frame.otw_stamp.is_some(),
            self.otw_right_slot.is_some() && frame.stereo_right_stamp.is_some(),
            frame.sensor_stamp.is_some(),
        );
        let views = self.planned_views(&frame, plan);
        if views.is_empty() {
            return Ok(());
        }
        self.drop_display_only_history();
        let drawn: Vec<_> = views.iter().map(|(slot, ..)| *slot).collect();
        let mut slots = Vec::with_capacity(views.len());
        let mut draws = BTreeMap::new();
        let mut w_draws = BTreeMap::new();
        let mut otw_records = views::OtwSlotRecords::new(frame.timestamp.as_secs_f32());
        for (slot, size, stamp, policy) in views {
            self.submit_probes(slot, size, &stamp, &frame)?;
            let scene = self.slot_aircraft_draws(slot, &stamp, &frame);
            w_draws.insert(slot, self.slot_weather_frame(slot, size, &stamp, &frame));
            let is_otw = slot == self.otw_slot || Some(slot) == self.otw_right_slot;
            if is_otw {
                self.record_otw_slot(
                    &mut otw_records,
                    slot == self.otw_slot,
                    slot,
                    size,
                    stamp,
                    scene.sunlit_bounds(),
                );
            }
            self.record_operator_scenery(&mut otw_records, slot, stamp, scene.sunlit_bounds());
            draws.insert(slot, scene);
            // The optical slot has no atmosphere. Only the OTW eyes and an operator
            // view provide the scenery records used by foliage and water.
            if !self.is_optical(slot) {
                let role = frame.camera_role(slot);
                self.record_atmosphere_slot(&mut otw_records, slot, size, stamp, role);
            }
            self.prev_slot_stamps.insert(slot, stamp);
            slots.push(ViewSlotEntry {
                slot,
                view: SlotView::External(stamp.external_view),
                policy,
            });
        }
        self.step_otw_scenery(otw_records);
        if let Ok(mut shared) = self.aircraft_draws.try_borrow_mut() {
            *shared = draws;
        }
        self.publish_weather_draws(w_draws);

        let mv = MultiViewFrame {
            timestamp: frame.timestamp,
            opaque_environment: true,
            request_overscan: self.request_overscan,
            slots,
        };
        self.runtime
            .with_runtime_context(|| self.map.run_multi_view_frame(mv))
            .map_err(|source| MapAdapterError::MultiView { source })?;
        self.mark_display_only(&drawn);
        if plan.otw {
            self.last_otw_stamp = frame.otw_stamp;
            self.panel_eye = self.panel_eye(&frame);
        }
        if plan.sensor {
            self.last_sensor_stamp = frame.sensor_stamp;
        }
        Ok(())
    }

    fn slot_aircraft_draws(
        &self,
        slot: ViewSlotId,
        stamp: &ConformalFrameStamp,
        frame: &TruthSceneFrame<'_>,
    ) -> SlotScene {
        let ownship_role = frame.camera_role(slot);
        let (sun_enu, raw_daylight) = sun_in_anchor_enu(stamp, self.sun_ecef);
        let daylight = weather::attenuate_daylight(raw_daylight, self.weather);
        let sky = SkyLight::new_with_weather(
            sun_enu,
            daylight,
            self.atmosphere_weather,
            stamp.anchor.altitude_msl_m as f32,
            self.weather.overcast_ambient_dim,
        );
        let Ok(mut library) = self.aircraft_library.try_borrow_mut() else {
            return SlotScene {
                draws: Vec::new(),
                shadow: None,
                sky,
            };
        };
        let polar_skiway = frame
            .polar_runway
            .filter(|r| r.threshold.latitude_deg.abs() > 85.05)
            .map(|r| {
                (
                    library.ensure_polar_skiway(PolarSkiwayKey::from_runway(r, stamp.render_body)),
                    r,
                )
            });
        let view = AircraftSlotView {
            stamp,
            sun_enu,
            daylight,
            ownship_role,
            slot,
            shutter_s: self.shutter_s,
            hide_cockpit_controls: self.hide_cockpit_controls,
            wipers_on_glass: self.weather.windshield.wiper_sweeping(),
            rain: crate::usd_pass::rain::retained(&self.weather),
        };
        SlotScene {
            draws: pack_slot_draws(&library, frame.aircraft, polar_skiway, &view),
            shadow: ownship_shadow(&library, frame.aircraft, &view),
            sky,
        }
    }
}
