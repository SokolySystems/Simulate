//! The panel among the other views of the cockpit.

use sim_glass_maps::{Charts, GlassMaps, MapSources};
use sim3x_panel::{Panel, standard_margin_px};
use tracing::warn;

use super::super::CockpitRig;
use super::Fitting;
use crate::flight::Flight;
use crate::map_rig::MapLibreRig;

impl CockpitRig {
    /// The glass panel, while the instruments are shown and `None` in an aircraft without
    /// one.
    #[must_use]
    pub fn glass_shown(&self) -> Option<&Panel> {
        self.glass
            .panel()
            .filter(|_| self.shows_instruments() && self.panels_apart.is_none())
    }

    /// The glass panel to work, on the same terms.
    pub fn glass_panel_mut(&mut self) -> Option<&mut Panel> {
        let shown = self.shows_instruments() && self.panels_apart.is_none();
        self.glass.panel_mut().filter(|_| shown)
    }

    /// Draws the panel of the aircraft `flight` flies, if it has one and it is shown.
    pub(in crate::cockpit_rig) fn draw_glass(&mut self, queue: &wgpu::Queue, flight: &Flight) {
        let Some((suite, database)) = flight.glass_in_use() else {
            self.glass = Fitting::None;
            return;
        };
        if !self.shows_instruments() || self.panels_apart.is_some() {
            return;
        }
        self.glass.ask(&self.device, suite.sensed.uptime_s);
        let Some(panel) = self.glass.panel_mut() else {
            return;
        };
        if panel.wants_maps() {
            panel.use_maps(self.maps.as_ref().and_then(MapLibreRig::glass_maps));
        }
        let window = self.surface_size;
        let margins = self
            .safe_area
            .margins_px(window.map(|px| px as f32), [standard_margin_px(window); 4]);
        panel.stand_in(window, margins);
        panel.draw((&self.device, queue), (suite, database));
    }
}

impl MapLibreRig {
    /// Maps for a glass panel, drawn by the same engine as the others and from the same
    /// tiles, but on surfaces of their own: nothing laid over the outside view is on them.
    fn glass_maps(&self) -> Option<GlassMaps> {
        let sources = self
            .offline_dem_zoom()
            .map_or_else(MapSources::real_world, MapSources::catalog)
            .with_charts(charts_blocking());
        GlassMaps::new(self.runtime().clone(), sources)
            .inspect_err(|error| warn!(%error, "the glass panel has no maps"))
            .ok()
    }
}

/// The published charts on this disk, which lie beside the navigation data.
#[cfg(not(target_arch = "wasm32"))]
fn charts_blocking() -> Charts {
    let (charts, left_out) = Charts::in_directories_blocking(&crate::app::panel_data());
    for error in left_out {
        warn!(%error, "the glass panel lacks a chart");
    }
    charts
}

/// A page has no disk to have charts on.
#[cfg(target_arch = "wasm32")]
fn charts_blocking() -> Charts {
    Charts::default()
}
