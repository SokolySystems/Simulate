//! Google Photorealistic 3D Tiles integration on [`CockpitRig`].

use sim_maplibre::{GoogleTilesConfig, GoogleTilesProgress, GoogleTilesStatus};

use super::CockpitRig;
use crate::map_rig::{MapLibreRig, ScenerySource};

impl CockpitRig {
    /// Updates the configured Google 3D Tiles BYOK/OAuth session and applies it to the active map rig.
    ///
    /// When `ScenerySource::Catalog` (Offline) is active, the 3D Tiles overlay remains disabled.
    pub fn set_google_3dtiles(&mut self, config: Option<GoogleTilesConfig>, online_scenery: bool) {
        self.google_tiles = config;
        if let Some(maps) = self.maps.as_mut() {
            let applied = if online_scenery {
                self.google_tiles.clone()
            } else {
                None
            };
            maps.set_google_3dtiles(applied);
        }
    }

    /// Reapplies stored Google 3D Tiles config after `rebuild_maps` for `source`.
    pub(super) fn sync_google_3dtiles(&mut self, source: Option<&ScenerySource>) {
        let online = matches!(source, Some(ScenerySource::RealWorld { .. }));
        if let Some(maps) = self.maps.as_mut() {
            let applied = if online {
                self.google_tiles.clone()
            } else {
                None
            };
            maps.set_google_3dtiles(applied);
        }
    }

    /// Current status of the active Google 3D Tiles streamer, if a map rig is active.
    #[must_use]
    pub fn google_3dtiles_status(&self) -> GoogleTilesStatus {
        self.maps
            .as_ref()
            .map_or(GoogleTilesStatus::Disabled, |m| m.google_3dtiles_status())
    }

    /// Foreground streaming progress of the active Google 3D Tiles streamer, if configured.
    #[must_use]
    pub fn google_3dtiles_progress(&self) -> Option<GoogleTilesProgress> {
        self.maps
            .as_ref()
            .and_then(MapLibreRig::google_3dtiles_progress)
    }
}
