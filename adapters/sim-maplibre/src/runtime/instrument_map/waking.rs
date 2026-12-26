//! When an [`InstrumentMapSurface`] that stands still has to draw again.

use std::time::Duration;

use super::{InstrumentMapSurface, backend::SurfaceBackend};

impl InstrumentMapSurface {
    /// Whether dirty state or arrived worker results are ready to render immediately.
    ///
    /// Time stands still for this question between two frames, so it never sees the end of
    /// a pause after a refused tile; [`Self::has_ready_work_at`] does.
    #[must_use]
    pub fn has_ready_work(&self) -> bool {
        match &self.backend {
            SurfaceBackend::Active { map, .. } => map.has_ready_work(),
            SurfaceBackend::DeferredChart(_) => false,
        }
    }

    /// [`Self::has_ready_work`] at `at` (the timeline of [`Self::render_chart_if_dirty`]),
    /// which also tells that a refused tile is to be asked for again.
    #[must_use]
    pub fn has_ready_work_at(&self, at: Duration) -> bool {
        match &self.backend {
            SurfaceBackend::Active { map, .. } => map.has_ready_work_at(Some(at)),
            SurfaceBackend::DeferredChart(_) => false,
        }
    }

    /// How long after `at` a refused tile is to be asked for again, or `None` when none
    /// waits. A host that sleeps between frames wakes then and draws.
    #[must_use]
    pub fn next_retry_delay(&self, at: Duration) -> Option<Duration> {
        match &self.backend {
            SurfaceBackend::Active { map, .. } => map.context().next_retry_delay_at(Some(at)),
            SurfaceBackend::DeferredChart(_) => None,
        }
    }
}
