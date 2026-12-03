//! Interactive EFB map picking and rubber-band route-leg drag preview methods on [`EfbRig`].

use sim_maplibre::{PickedAirport, RouteLegDragPreview, RouteLegHit};

use super::EfbRig;

impl EfbRig {
    /// Syncs registered ad-hoc/supplemental airports into [`sim_maplibre::EfbMapSurface`].
    pub(super) fn sync_extra_airports(&mut self) {
        let extra = self.extra_airports.values().cloned().collect();
        self.surface.set_extra_airports(extra);
    }

    /// Picks the nearest visible airport to physical texture pixel `at_px` within `radius_css_px`.
    #[must_use]
    pub fn pick_airport_at(&self, at_px: [f32; 2], radius_css_px: f32) -> Option<PickedAirport> {
        let radius_px = radius_css_px * self.surface.pixel_ratio() as f32;
        self.surface.pick_airport(self.mode(), at_px, radius_px)
    }

    /// Picks the nearest flight-plan leg to physical texture pixel `at_px` within `radius_css_px`.
    #[must_use]
    pub fn pick_route_leg_at(&self, at_px: [f32; 2], radius_css_px: f32) -> Option<RouteLegHit> {
        let radius_px = radius_css_px * self.surface.pixel_ratio() as f32;
        self.surface.pick_route_leg(self.mode(), at_px, radius_px)
    }

    /// Updates or clears the rubber-band leg-drag preview overlay on the EFB map.
    pub fn set_leg_drag_preview(&mut self, preview: Option<RouteLegDragPreview>) {
        self.surface.set_leg_drag_preview(preview);
        self.dirty = true;
    }
}
