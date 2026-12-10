//! Google Photorealistic 3D Tiles hooks on [`MapLibreRig`].

use sim_maplibre::{GoogleTilesConfig, GoogleTilesProgress, GoogleTilesStatus};

use super::MapLibreRig;

impl MapLibreRig {
    /// Configures or disables Google Photorealistic 3D Tiles on the physical OTW view.
    ///
    /// Optical/EVS sensor slots (`TruthSceneMap::sensor_slot`) stay isolated on open DEM/catalogs.
    pub fn set_google_3dtiles(&mut self, config: Option<GoogleTilesConfig>) {
        self.truth.set_google_3dtiles(config);
    }

    /// Current status and aggregated copyright attribution of the active OTW 3D Tiles overlay.
    #[must_use]
    pub fn google_3dtiles_status(&self) -> GoogleTilesStatus {
        self.truth.google_3dtiles_status()
    }

    /// Foreground streaming progress for the active OTW 3D Tiles overlay, if configured.
    #[must_use]
    pub fn google_3dtiles_progress(&self) -> Option<GoogleTilesProgress> {
        self.truth.google_3dtiles_progress()
    }

    /// Pending terrain/imagery drape jobs waiting on the OTW view slot.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    #[must_use]
    pub fn otw_pending_drapes(&self) -> usize {
        self.truth.otw_pending_drapes()
    }

    /// Drapes redrawn during the most recent truth-scene frame.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    #[must_use]
    pub fn drape_redraws_last_frame(&self) -> u32 {
        self.truth.drape_redraws_last_frame()
    }
}
