//! The panel among the other views of the cockpit.

use sim_glass_maps::{GlassMaps, MapSources};
use tracing::warn;

use super::super::CockpitRig;
use super::{Fitting, GlassPanel};
use crate::flight::Flight;
use crate::map_rig::MapLibreRig;

impl CockpitRig {
    /// The glass panel, while the instruments are shown and `None` in an aircraft without
    /// one.
    #[must_use]
    pub fn glass_shown(&self) -> Option<&GlassPanel> {
        self.glass
            .panel()
            .filter(|_| self.shows_instruments() && self.panels_apart.is_none())
    }

    /// The glass panel to work, on the same terms.
    pub fn glass_panel_mut(&mut self) -> Option<&mut GlassPanel> {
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
        let engine = self.maps.as_ref();
        let Some(panel) = self.glass.panel_mut() else {
            return;
        };
        panel.draw(
            (&self.device, queue),
            (self.surface_size, self.safe_area),
            (suite, database),
            || engine.and_then(MapLibreRig::glass_maps),
        );
    }
}

impl MapLibreRig {
    /// Maps for a glass panel, drawn by the same engine as the others and from the same
    /// tiles, but on surfaces of their own: nothing laid over the outside view is on them.
    fn glass_maps(&self) -> Option<GlassMaps> {
        let sources = self
            .offline_dem_zoom()
            .map_or_else(MapSources::real_world, MapSources::catalog);
        GlassMaps::new(self.runtime().clone(), sources)
            .inspect_err(|error| warn!(%error, "the glass panel has no maps"))
            .ok()
    }
}
