//! Zero-leakage Google Photorealistic 3D Tiles BYOK controls, paste handling, and attribution.

use sim_maplibre::{GoogleTilesConfig, GoogleTilesStatus, HostGpu, SecretString};
use sim_render::Renderer;
use tracing::info;
use winit::event::{ElementState, KeyEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};

use super::FlightApp;
use crate::cockpit_rig::CockpitRig;
use crate::cockpit_rig::efb_chrome::EfbChrome;
use crate::esc_menu::{
    EscMenu, HubTab, HubView, LoadingChrome, MenuCommand, OverlayContent, SceneryMode,
    menu_input_for_key_in_text,
};
use crate::flight::SpaceHudChrome;
use crate::platform;

/// Shares the window's live [`wgpu`] GPU objects with [`CockpitRig`].
pub fn host_gpu(renderer: &Renderer) -> HostGpu {
    HostGpu {
        instance: renderer.instance().clone(),
        adapter: renderer.adapter().clone(),
        device: renderer.device().clone(),
        queue: renderer.queue().clone(),
    }
}

pub(super) fn overlay_content_for_menu<'a>(
    (view, menu): (Option<&'a HubView>, &EscMenu),
    hint: Option<&'a str>,
    chrome: Option<&'a EfbChrome>,
    space: Option<&'a SpaceHudChrome>,
    attribution: Option<&'a str>,
    loading: Option<&'a LoadingChrome>,
    performance: Option<crate::cockpit_rig::Performance>,
) -> OverlayContent<'a> {
    match (view, hint, chrome, space, attribution, loading, performance) {
        (Some(view), ..) => OverlayContent::Hub {
            view,
            highlights: menu.highlights(),
        },
        (None, Some(banner), None, None, None, None, None) => OverlayContent::Banner(banner),
        (None, None, None, None, None, None, None) => OverlayContent::Hidden,
        (None, banner, efb, space, attribution, loading, performance) => {
            OverlayContent::FlightChrome {
                banner,
                efb,
                space,
                attribution,
                loading,
                performance,
            }
        }
    }
}

impl FlightApp {
    /// Whether a session BYOK Google 3D Tiles key is currently stored in process memory.
    pub(in super::super) const fn google_key_active(&self) -> bool {
        self.google_3dtiles_key.is_some()
    }

    /// Current status of the OTW Google Photorealistic 3D Tiles streamer.
    pub(in super::super) fn google_3dtiles_status(&self) -> GoogleTilesStatus {
        self.cockpit_rig.as_ref().map_or(
            GoogleTilesStatus::Disabled,
            CockpitRig::google_3dtiles_status,
        )
    }

    /// Credits follow the currently mounted visual source.
    pub(super) fn scenery_attribution(&self) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(source) = self
            .cockpit_rig
            .as_ref()
            .and_then(CockpitRig::maps)
            .and_then(|maps| maps.earth3d_attribution.as_ref())
        {
            return Some(source.clone());
        }
        if !self.google_key_active() || self.hub.scenery != SceneryMode::Online {
            return None;
        }
        match self.google_3dtiles_status() {
            GoogleTilesStatus::Active { attribution, .. } if !attribution.is_empty() => {
                Some(attribution)
            }
            _ => None,
        }
    }

    /// Applies the active in-memory BYOK key (if any) to `cockpit_rig` under Online scenery.
    pub(in super::super) fn apply_google_3dtiles_to_cockpit(&mut self) {
        let Some(cockpit) = self.cockpit_rig.as_mut() else {
            return;
        };
        let online = self.hub.scenery == SceneryMode::Online;
        let cfg = self
            .google_3dtiles_key
            .as_ref()
            .filter(|k| !k.is_empty())
            .cloned()
            .map(GoogleTilesConfig::byok);
        cockpit.set_google_3dtiles(cfg, online);
        self.arm_scenery_warmup();
    }

    pub(super) fn apply_google_command(&mut self, command: MenuCommand) -> Option<bool> {
        match command {
            MenuCommand::PasteGoogleKey => {
                self.handle_paste_google_key();
                Some(false)
            }
            MenuCommand::ApplyGoogleKey => Some(self.handle_apply_google_key()),
            MenuCommand::ClearGoogleKey => {
                self.handle_clear_google_key();
                Some(false)
            }
            _ => None,
        }
    }

    /// Routes paste shortcuts and open-hub keystrokes, including raw key entry when the BYOK box is active.
    pub(in super::super) fn dispatch_menu_key(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &KeyEvent,
    ) -> bool {
        let open = self.esc_menu.is_open();
        if !open && self.handle_warmup_key(event) {
            return true;
        }
        if open && self.handle_google_paste_shortcut(event) {
            return true;
        }
        if let Some(input) = menu_input_for_key_in_text(
            event,
            open,
            self.hub.shift,
            self.esc_menu.google_key_editing(),
        ) {
            self.handle_menu_input(event_loop, input);
            return true;
        }
        false
    }

    /// Handles `Cmd+V` / `Ctrl+V` when the Flight hub tab is open.
    pub(in super::super) fn handle_google_paste_shortcut(&mut self, event: &KeyEvent) -> bool {
        if !self.esc_menu.is_open()
            || self.esc_menu.tab() != HubTab::Flight
            || (!self.hub.command && !self.hub.control)
            || event.state != ElementState::Pressed
            || event.repeat
        {
            return false;
        }
        let PhysicalKey::Code(KeyCode::KeyV) = event.physical_key else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.handle_paste_google_key();
        true
    }

    /// Receives an asynchronously pasted clipboard secret (from the browser) while menus are open.
    #[cfg(target_arch = "wasm32")]
    pub(in super::super) fn apply_pasted_google_key(&mut self, secret: SecretString) {
        if !self.esc_menu.is_open() || secret.is_empty() {
            return;
        }
        self.esc_menu.replace_google_key_draft(secret);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn handle_paste_google_key(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(secret) = platform::read_clipboard_secret() {
            let _ = &secret;
            self.esc_menu.replace_google_key_draft(secret);
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            platform::request_clipboard_paste(self.proxy.clone());
        }
        let _ = std::marker::PhantomData::<SecretString>;
    }

    fn handle_apply_google_key(&mut self) -> bool {
        let draft = self.esc_menu.take_google_key_draft();
        let applied = !draft.is_empty();
        if applied {
            self.google_3dtiles_key = Some(draft);
        }
        self.apply_google_3dtiles_to_cockpit();
        info!(
            active = self.google_key_active(),
            online = self.hub.scenery == SceneryMode::Online,
            "updated session Google 3D Tiles BYOK configuration"
        );
        applied && self.google_key_active()
    }

    fn handle_clear_google_key(&mut self) {
        self.esc_menu.clear_google_key_draft();
        self.google_3dtiles_key = None;
        self.apply_google_3dtiles_to_cockpit();
        info!("cleared session Google 3D Tiles BYOK key from memory");
    }

    /// Applies desktop `--demo` and `--sky` CLI launch overrides on startup (no-op on WASM).
    pub(in super::super) fn apply_launch_options(
        &mut self,
    ) -> Result<(), crate::error::AppSimError> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let opts = platform::launch_options();
            if let Some(demo) = opts.demo {
                let (lat_deg, lon_deg, alt_msl_m, heading_deg) = demo.airborne_pose();
                self.flight
                    .spawn_airborne_at(lat_deg, lon_deg, alt_msl_m, heading_deg)?;
                self.hub.scenery = SceneryMode::Online;
                let vehicle = self.flight.preferred_vehicle();
                self.mapper.set(
                    sim_input::Control::Throttle,
                    super::trim_throttle(vehicle, false),
                );
                self.controls.sync_live(self.mapper.controls());
                self.sky
                    .set_mode(opts.sky.unwrap_or(sim_navigate::SkyTimeMode::Noon));
                if !self.google_key_active() {
                    self.esc_menu.open_for_google_byok();
                    tracing::warn!(
                        "Google 3D Tiles API key not set; opened BYOK input in app window \
                         (paste/type key and click APPLY, press ESC to fly terrain-only, or \
                         set SIMULATE_GOOGLE_3DTILES_KEY in your shell for development)"
                    );
                }
            } else if let Some(sky) = opts.sky {
                self.sky.set_mode(sky);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = self;
        }
        Ok(())
    }
}
