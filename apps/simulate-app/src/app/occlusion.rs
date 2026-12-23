//! Window occlusion tracking and background cadence scheduling for [`FlightApp`].

use tracing::info;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

use super::FlightApp;
#[cfg(not(target_arch = "wasm32"))]
use crate::cockpit_rig::CockpitRig;

impl FlightApp {
    pub(super) fn set_occluded(&mut self, occluded: bool) {
        if self.occluded == occluded {
            return;
        }
        self.occluded = occluded;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.next_occluded_tick = None;
        }
        info!(occluded, "window occlusion changed");
        if !occluded {
            self.flight.note_wall_break();
            self.has_drawn_world = false;
            if let Some(rig) = self.cockpit_rig.as_mut() {
                rig.resume_window();
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn panel_bridge_has_clients(&self) -> bool {
        self.panel_bridge
            .as_ref()
            .is_some_and(super::panel_bridge::AppPanelBridge::has_clients)
    }

    /// Drives the window's frame loop: full display-link VSync while visible, or a gentle
    /// offscreen-only pulse while occluded so unpaused flight and in-flight map tiles stay
    /// resident in VRAM without touching `surface.get_current_texture()`.
    pub(super) fn pace_after_events(&mut self, event_loop: &ActiveEventLoop) {
        // A page's map is on screen of its own and keeps the frame loop going.
        if !self.occluded || self.page_map.is_some() {
            event_loop.set_control_flow(ControlFlow::Wait);
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let sim_running = self.view_and_time_scale().1 != sim_scenario::SimTimeScale::Paused;
            let maps = self.cockpit_rig.as_ref().and_then(CockpitRig::maps);
            let maps_streaming = maps.is_some_and(crate::map_rig::MapLibreRig::needs_redraw);
            let panel_clients = self.panel_bridge_has_clients() || self.glass.link.has_stations();
            let active = sim_running || maps_streaming || panel_clients;
            let ms = if panel_clients {
                16
            } else if active {
                50
            } else {
                250
            };
            let interval = std::time::Duration::from_millis(ms);
            let now = std::time::Instant::now();
            let due = self.next_occluded_tick.unwrap_or(now);
            let next = if active && now >= due {
                self.redraw(event_loop);
                std::time::Instant::now() + interval
            } else if active {
                due.min(now + interval)
            } else {
                now + interval
            };
            self.next_occluded_tick = Some(next);
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
        #[cfg(target_arch = "wasm32")]
        {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
