//! The `Esc` Flight Hub in the app: its status, layout, drawing with the live hangar
//! preview, and the commands only the hub issues.

use sim_input::Control;
use sim_scenario::SimTimeScale;
use tracing::info;
use winit::event_loop::ActiveEventLoop;

use super::FlightApp;
use crate::controls::{VehicleClass, control_value};
use crate::esc_menu::view::TimelineScrub;
use crate::esc_menu::{
    AvionicsLayout, HubTab, HubView, MenuCommand, MenuStatus, RateChoice, SceneryMode,
};
use crate::map_rig::{AvionicsPreset, ScenerySource};
use crate::vehicles::FreeFlightVehicle;

mod controls;
mod display;
mod globe;
mod google_3dtiles;
mod liveries;
mod overlay_defaults;
mod quads;
mod spawn;
#[cfg(test)]
mod tests;
mod weather;

pub use google_3dtiles::host_gpu;
use google_3dtiles::overlay_content_for_menu;
pub use quads::{hub_preview_view, hub_quads};

/// Seconds the scenario takeover hint stays up after the pilot touches the controls.
const HINT_HOLD_S: f64 = 4.0;
/// Stick deflection that counts as the pilot trying to fly a scenario.
const HINT_DEFLECTION: f64 = 0.3;
/// The takeover hint.
pub const TAKEOVER_HINT: &str = "AUTOPILOT SCENARIO - PRESS M OR ESC TO TAKE MANUAL CONTROL";

/// Hub selections that live outside the menu state machine.
#[derive(Debug, Clone, Copy)]
pub struct HubSettings {
    /// Instrument fit.
    pub layout: AvionicsLayout,
    /// Tile source.
    pub scenery: SceneryMode,
    /// Interactive scenery resolution and performance readout opt-ins.
    pub(crate) presentation: crate::cockpit_rig::PresentationSettings,
    /// Whether `Shift` is held (for `Shift+Tab`).
    pub shift: bool,
    /// Whether `Cmd` / `Super` is held (for `Cmd+Q` and `Cmd+V`).
    pub command: bool,
    /// Whether `Ctrl` is held (for `Ctrl+V`).
    pub control: bool,
    /// Seconds left on the takeover hint.
    pub hint_s: f64,
    /// What a held left button is dragging.
    pub drag: Option<super::pointer::PointerDrag>,
    /// The airframe whose default overlays the cockpit last took.
    pub overlays: overlay_defaults::OverlayDefaults,
}

impl HubSettings {
    /// Starting selections for `scenery`.
    #[must_use]
    pub fn new(scenery: &ScenerySource) -> Self {
        Self {
            layout: AvionicsLayout::FullGlass,
            presentation: Default::default(),
            scenery: match scenery {
                ScenerySource::Catalog => SceneryMode::Offline,
                ScenerySource::RealWorld { .. } => SceneryMode::Online,
            },
            shift: false,
            command: false,
            control: false,
            hint_s: 0.0,
            drag: None,
            overlays: overlay_defaults::OverlayDefaults::default(),
        }
    }
}

/// The hub's instrument fit for what the cockpit shows: the dock hidden is HUD only,
/// the map-less preset is the basic six, and any map preset is full glass. Without
/// maps the preset is unknown, so a shown dock keeps the selected panel fit.
#[must_use]
pub fn shown_layout(
    instruments: bool,
    preset: Option<AvionicsPreset>,
    selected: AvionicsLayout,
) -> AvionicsLayout {
    match (instruments, preset) {
        (false, _) => AvionicsLayout::HudOnly,
        (true, Some(AvionicsPreset::NoMapGauges)) => AvionicsLayout::BasicSix,
        (true, Some(_)) => AvionicsLayout::FullGlass,
        (true, None) if selected == AvionicsLayout::HudOnly => AvionicsLayout::FullGlass,
        (true, None) => selected,
    }
}

/// The control class of a free-flight plant.
#[must_use]
pub const fn vehicle_class(vehicle: FreeFlightVehicle) -> VehicleClass {
    match vehicle {
        FreeFlightVehicle::AviateX500Direct => VehicleClass::Multirotor,
        FreeFlightVehicle::JsbsimC172
        | FreeFlightVehicle::JsbsimC172p
        | FreeFlightVehicle::JsbsimP38g
        | FreeFlightVehicle::AviateFixedWingDirect
        | FreeFlightVehicle::C172Mission
        | FreeFlightVehicle::Kinematic
        | FreeFlightVehicle::External(_) => VehicleClass::FixedWing,
    }
}

/// Throttle a fresh spawn of `vehicle` trims to: centred hold for the X500 (whose ground
/// spawn is a low hover), cruise power for the Aviate fixed-wing (whose ground spawn starts
/// airborne), idle for aeroplanes on the ground, cruise power otherwise.
#[must_use]
pub const fn trim_throttle(vehicle: FreeFlightVehicle, on_ground: bool) -> f64 {
    match (vehicle, on_ground) {
        (FreeFlightVehicle::AviateX500Direct, _) => 0.5,
        (FreeFlightVehicle::AviateFixedWingDirect, _) | (_, false) => 0.65,
        (_, true) => 0.0,
    }
}

impl FlightApp {
    /// Trims the throttle for the free-flight spawn just made and follows its control class.
    /// Gives the cockpit the flown airframe's default overlays when the airframe
    /// changes; toggles made since are kept until the next change.
    pub(super) fn apply_vehicle_overlays(&mut self) {
        let Some(rig) = self.cockpit_rig.as_mut() else {
            return;
        };
        let airframe = self.flight.free_vehicle();
        if let Some([dock, hud]) = self
            .hub
            .overlays
            .on_airframe(airframe, &mut self.hub.layout)
        {
            rig.set_show_instruments(dock);
            rig.set_show_conformal_hud(hud);
        }
    }

    pub(super) fn after_spawn(&mut self) {
        self.apply_vehicle_overlays();
        if let Some(vehicle) = self.flight.free_vehicle() {
            let throttle = trim_throttle(vehicle, self.flight.spawned_on_ground());
            self.mapper.set(Control::Throttle, throttle);
            self.controls.set_vehicle_class(vehicle_class(vehicle));
            self.esc_menu.sync_vehicle(&self.catalog, vehicle);
        }
        self.controls.sync_live(self.mapper.controls());
    }

    /// What the hub shows about the current flight.
    pub(super) fn menu_status(&self) -> MenuStatus {
        let profile = self.flight.profile();
        let rig = self.cockpit_rig.as_ref();
        let sup = rig.map(|r| r.supervisor());
        let (hangar_liveries, active_livery_index, active_livery_name) =
            self.hangar_livery_status();
        let weather = self.flight.weather_status();
        let linked = self.flight.weather_selected();
        MenuStatus {
            pacing: self.flight.pacing_stats(),
            presentation: self.hub.presentation,
            performance: self.window_report(),
            history_s: self.flight.history_span_s(),
            rewind_offset_s: self.flight.rewind_offset_s(),
            epoch: rig.map_or(0, |r| r.guidance_epoch()),
            sensor_preview_idle: rig.is_some_and(|r| r.preview_is_idle(&self.flight)),
            sensor_frames: rig
                .and_then(|r| r.maps())
                .map_or(0, |m| m.sensor_frame_count()),
            sensor_last_s: self.last_optical_seconds(),
            scenario: profile
                .map_or("FREE FLIGHT", sim_scenario::ScenarioProfile::title)
                .to_owned(),
            scenario_active: profile.is_some(),
            airport: sup
                .map_or("", |s| s.effective_airport_code(profile))
                .to_owned(),
            aircraft: self.flight.preferred_vehicle().title().to_owned(),
            active_vehicle: self.flight.free_vehicle(),
            sky: self.sky.mode().label().to_owned(),
            atmosphere: if linked {
                weather
                    .live_status
                    .clone()
                    .unwrap_or_else(|| weather.preset.label().to_owned())
            } else {
                self.sky.atmosphere().weather_label().to_owned()
            },
            wind: if linked {
                format!("{:.0} KT", weather.wind_speed_kt)
            } else {
                self.sky.atmosphere().wind_label().to_owned()
            },
            exposure: self.sky.atmosphere().exposure_label(),
            paused: true,
            rate: sup.map_or(RateChoice::Real, |s| RateChoice::of(s.time_scale())),
            layout: self.hub.layout,
            cockpit: crate::esc_menu::view::CockpitStatus {
                show_pfd: rig.is_none_or(crate::cockpit_rig::CockpitRig::shows_pfd),
                show_hsi: rig.is_none_or(crate::cockpit_rig::CockpitRig::shows_hsi),
                show_hud: rig.is_none_or(crate::cockpit_rig::CockpitRig::shows_conformal_hud),
                show_cockpit_interior: rig
                    .is_none_or(crate::cockpit_rig::CockpitRig::shows_cockpit_interior),
                glance: self.touch.automatic_return(),
            },
            scenery: self.hub.scenery,
            auto_rotate: self.hangar.as_ref().is_none_or(|h| h.auto_rotate()),
            hangar_liveries,
            active_livery_index,
            active_livery_name,
            npc_count: self.flight.npc_count(),
            google_key_active: self.google_key_active(),
            google_3dtiles_status: self.google_3dtiles_status(),
            controls: controls::controls_status(&self.controls),
            weather,
            airport_lighting: rig.map_or_else(
                crate::esc_menu::view::AirportLightingUiStatus::default,
                |r| r.airport_lighting_ui_status(self.flight.now(), profile),
            ),
        }
    }

    /// The hub laid out for the current window and state.
    pub(super) fn hub_view(&self) -> HubView {
        HubView::build(
            &self.esc_menu,
            &self.catalog,
            &self.menu_status(),
            self.surface_size(),
        )
    }

    /// Counts down the takeover hint, restarting it while the pilot moves the controls of a
    /// scripted scenario.
    pub(super) fn update_takeover_hint(&mut self, elapsed_s: f64) {
        let live = self.mapper.controls();
        let deflected = [Control::Roll, Control::Pitch, Control::Yaw]
            .into_iter()
            .any(|c| control_value(&live, c).abs() > HINT_DEFLECTION);
        let trying = deflected || self.keyboard.any_held();
        if self.flight.profile().is_some() && !self.esc_menu.is_open() && trying {
            self.hub.hint_s = HINT_HOLD_S;
        } else if self.flight.profile().is_none() {
            self.hub.hint_s = 0.0;
        } else {
            self.hub.hint_s = (self.hub.hint_s - elapsed_s.max(0.0)).max(0.0);
        }
    }

    /// Draws the open hub (with the hangar preview or the airport globe on their tabs), or
    /// the in-flight chrome: the EFB's buttons and the takeover hint.
    pub(super) fn render_menu(&mut self, event_loop: &ActiveEventLoop, elapsed_s: f64) {
        let view = self.esc_menu.is_open().then(|| self.hub_view());
        let hangar_model = view
            .as_ref()
            .filter(|_| self.esc_menu.tab() == HubTab::Hangar)
            .and_then(|v| {
                Some((
                    v.preview_px()?,
                    self.catalog.vehicles.get(self.esc_menu.vehicle())?.model,
                ))
            });
        let globe_size = view
            .as_ref()
            .filter(|_| self.esc_menu.tab() == HubTab::World)
            .and_then(HubView::preview_px);
        let live = self.controls.live();
        let chrome = self.efb_chrome();
        let space = self.flight.space_hud_chrome();
        let hint = self
            .efb_workspace
            .ad_hoc
            .pick_mode
            .banner_prompt()
            .or_else(|| (self.hub.hint_s > 0.0).then_some(TAKEOVER_HINT));
        let attribution = self.scenery_attribution();
        let loading = self.loading_chrome();
        let performance = self
            .cockpit_rig
            .as_ref()
            .filter(|_| {
                self.hub.presentation.overlay && loading.is_none() && !self.esc_menu.is_open()
            })
            .and_then(crate::cockpit_rig::CockpitRig::live_performance);
        let overlay_err = {
            let (Some(renderer), Some(overlay)) = (&self.renderer, self.menu_overlay.as_mut())
            else {
                return;
            };
            let content = overlay_content_for_menu(
                (view.as_ref(), &self.esc_menu),
                hint,
                chrome.as_ref(),
                space.as_ref(),
                attribution.as_deref(),
                loading.as_ref(),
                performance,
            );
            overlay
                .render(
                    renderer.device(),
                    renderer.queue(),
                    content,
                    renderer.surface_size(),
                )
                .err()
        };
        if let Some(err) = overlay_err {
            return self.fail(event_loop, "drawing the flight hub failed", &err);
        }
        self.render_hangar_preview(hangar_model, live, elapsed_s);
        self.hub_preview = view.and_then(|v| v.preview_viewport());
        if let Some(size) = globe_size {
            self.render_globe(size);
        }
    }

    /// Applies a command only the hub issues; returns whether the hub should close.
    pub(super) fn apply_hub_command(
        &mut self,
        event_loop: &ActiveEventLoop,
        command: MenuCommand,
    ) -> bool {
        match command {
            MenuCommand::Rate(rate) => self.set_rate(rate.time_scale()),
            MenuCommand::Layout(layout) => self.set_layout(event_loop, layout),
            MenuCommand::ToggleCockpit(option) => self.toggle_cockpit(option),
            MenuCommand::Scenery(mode) => self.set_scenery(mode),
            other if let Some(close) = self.apply_google_command(other) => return close,
            MenuCommand::Atmosphere(step) if self.flight.weather_selected() => {
                self.flight.cycle_weather_preset(step);
            }
            MenuCommand::AtmosphereWind(step) if self.flight.weather_selected() => {
                self.flight
                    .step_weather_param(crate::esc_menu::view::WeatherParamId::WindSpd, step);
            }
            other if self.sky.apply_atmosphere_command(other) => {}
            MenuCommand::PreviewVehicle(_) => {}
            MenuCommand::Scrub(scrub) => self.scrub_timeline(event_loop, scrub),
            MenuCommand::ResetHangarView => {
                if let Some(h) = self.hangar.as_mut() {
                    h.reset_view();
                }
            }
            MenuCommand::ToggleAutoRotate => {
                if let Some(h) = self.hangar.as_mut() {
                    h.toggle_auto_rotate();
                }
            }
            MenuCommand::SelectLivery(index) => self.select_hangar_livery(index),
            MenuCommand::ImportExternalLivery => self.import_hangar_livery(),
            MenuCommand::SpawnGroundNpc => self.spawn_selected_ground_npc(),
            MenuCommand::ClearNpcs => self.clear_hangar_npcs(),
            MenuCommand::ApplyVehicle { vehicle, mode } => {
                return self.apply_vehicle(event_loop, vehicle, mode);
            }
            MenuCommand::Spawn {
                aerodrome,
                runway,
                mode,
            } => {
                return self.spawn(event_loop, aerodrome, runway, mode);
            }
            MenuCommand::LaunchScenario(index) => {
                let profile = self.catalog.scenarios.get(index).and_then(|s| s.profile);
                self.select(event_loop, profile);
                return true;
            }
            MenuCommand::TowerLighting(step) => {
                if let Some(rig) = self.cockpit_rig.as_mut() {
                    let mode = rig.step_tower_lighting(step == crate::esc_menu::Step::Next);
                    info!(mode = mode.label(), "updated tower runway lighting mode");
                }
            }
            MenuCommand::KeyPclPtt => {
                if let Some(rig) = self.cockpit_rig.as_mut() {
                    let outcome = rig.key_com1_ptt(self.flight.now(), self.flight.profile());
                    info!(?outcome, "hub PCL PTT clicked");
                }
            }
            MenuCommand::TuneCom1Pcl => {
                if let Some(rig) = self.cockpit_rig.as_mut() {
                    let khz = rig.tune_com1_pcl(self.flight.profile());
                    info!(com1_khz = khz, "tuned COM1 to airport PCL frequency");
                }
            }
            other => {
                if !self.apply_weather_command(other) {
                    self.apply_control_command(other);
                }
            }
        }
        false
    }

    /// Moves the held flight along its rewind history.
    fn scrub_timeline(&mut self, event_loop: &ActiveEventLoop, scrub: TimelineScrub) {
        let moved = match scrub {
            TimelineScrub::Forward(seconds) => self.flight.scrub_by_seconds(f64::from(seconds)),
            TimelineScrub::Live => self.flight.scrub_to_live(),
            TimelineScrub::Permille(p) => self.flight.scrub_to_fraction(f64::from(p) / 1000.0),
        };
        match moved {
            Ok(true) => {
                if let Some(rig) = self.cockpit_rig.as_mut() {
                    rig.invalidate_chart();
                }
                info!(
                    ?scrub,
                    offset_s = self.flight.rewind_offset_s(),
                    "scrubbed timeline"
                );
            }
            Ok(false) => {}
            Err(err) => self.fail(event_loop, "scrubbing the rewind timeline failed", &err),
        }
    }

    fn set_rate(&mut self, scale: SimTimeScale) {
        if let Some(rig) = self.cockpit_rig.as_mut() {
            rig.supervisor_mut().set_time_scale(scale);
            info!(?scale, "set simulation rate");
        }
    }

    fn set_layout(&mut self, event_loop: &ActiveEventLoop, layout: AvionicsLayout) {
        let Some(rig) = self.cockpit_rig.as_mut() else {
            return;
        };
        let (preset, instruments) = match layout {
            AvionicsLayout::FullGlass => (Some(AvionicsPreset::GlassCockpit), true),
            AvionicsLayout::BasicSix => (Some(AvionicsPreset::NoMapGauges), true),
            AvionicsLayout::HudOnly => (None, false),
        };
        rig.set_show_instruments(instruments);
        rig.set_show_conformal_hud(true);
        if let Some(preset) = preset
            && let Err(err) = rig.set_avionics_preset(preset)
        {
            return self.fail(event_loop, "switching avionics layout failed", &err);
        }
        self.hub.layout = layout;
    }

    fn set_scenery(&mut self, mode: SceneryMode) {
        let (Some(renderer), Some(rig)) = (self.renderer.as_ref(), self.cockpit_rig.as_mut())
        else {
            return;
        };
        let source = match mode {
            SceneryMode::Online => ScenerySource::real_world_from_environment(),
            SceneryMode::Offline => ScenerySource::Catalog,
        };
        let enable = renderer.backend() != wgpu::Backend::Gl;
        rig.rebuild_maps(host_gpu(renderer), enable.then_some(&source));
        self.flight
            .world_surface()
            .set_ad_hoc_strips(self.catalog.ad_hoc_strips());
        self.sync_ad_hoc_to_rig();
        self.sync_efb_route_to_rig();
        self.hub.scenery = mode;
        self.apply_google_3dtiles_to_cockpit();
        info!(scenery = mode.label(), "switched scenery source");
    }
}
