//! Changing what a live [`InstrumentMapSurface`] draws, and telling when its tiles are in.

use maplibre::style::Style;

use super::{InstrumentMapSurface, backend::SurfaceBackend};
use crate::{MapAdapterError, runtime::tile_json::resolve_cached_or_strip_tile_json};

impl InstrumentMapSurface {
    /// Draws `style` from the next frame, keeping the tiles of every source both styles
    /// have. A TileJSON source is resolved from cached documents alone
    /// ([`crate::is_tile_json_cached`]) and dropped otherwise, so the call never waits for
    /// the network.
    ///
    /// What the surface was built able to draw stays: a conformal surface whose first style
    /// had no draped layers draws none of this style's, and a chart built without labels
    /// letters nothing.
    pub fn set_style(&mut self, mut style: Style) -> Result<(), MapAdapterError> {
        match &mut self.backend {
            SurfaceBackend::Active { map, .. } => {
                resolve_cached_or_strip_tile_json(&mut style);
                let _changes = self.runtime.with_runtime_context(|| map.set_style(style));
            }
            SurfaceBackend::DeferredChart(deferred) => deferred.style = style,
        }
        self.invalidate();
        Ok(())
    }

    /// Whether tiles are on their way into the picture: wanted, fetched, or not yet drawn.
    ///
    /// [`Self::needs_redraw`] answers for every frame of a map that also animates, which
    /// one with terrain under a camera of its own always does.
    #[must_use]
    pub fn awaits_tiles(&self) -> bool {
        match &self.backend {
            SurfaceBackend::Active { map, slot } => {
                let reasons = map.redraw_reasons();
                reasons.loading
                    || reasons.awaiting_images
                    || reasons.worker_results
                    || map
                        .view_slot_pending_drapes(*slot)
                        .is_ok_and(|pending| pending > 0)
            }
            SurfaceBackend::DeferredChart(_) => false,
        }
    }
}
