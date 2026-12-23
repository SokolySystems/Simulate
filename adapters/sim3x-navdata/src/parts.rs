//! What a database is built from, and where a host's files are found.

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use flightbag_core::AirportDatabase;

use crate::error::NavDataError;
use crate::terrain::TerrainHeights;

/// The names the packs have in a directory of compiled data.
const WAYPOINTS: &str = "nasr_waypoints.bin";
const PROCEDURES: &str = "cifp_procedures.bin";
const AIRSPACE: &str = "airspace.pmtiles";
/// The names the FAA gives its text files.
const SERVICE_LEVELS: &str = "FAACIFP18";
const OBSTACLES: &str = "DOF.DAT";
/// Say which cycle the packs beside them are of.
const MANIFESTS: [&str; 2] = ["flightbag_nasr_manifest.json", "manifest.json"];

/// The data of a database. Every part but the airports can be missing.
#[derive(Clone)]
pub struct Parts {
    /// Airports, runways and frequencies. The default is the database embedded in the
    /// program.
    pub airports: Arc<AirportDatabase>,
    /// Navaids, fixes, visual points and radio sites: a `SIMWPT01` or `SIMWPT02` pack.
    pub waypoints: Option<Vec<u8>>,
    /// The cycle of the waypoint pack, `2611`, which the pack itself does not say.
    pub waypoint_cycle: Option<String>,
    /// Procedures and airways: an `FBCIFP01` pack.
    pub procedures: Option<Vec<u8>>,
    /// The ARINC 424 text the procedure pack was compiled from, `FAACIFP18`. Only it says
    /// which satellite approaches are published as LPV or LNAV/VNAV. It must be of the
    /// pack's own cycle.
    pub service_levels: Option<Vec<u8>>,
    /// Airspace: a compiled PMTiles archive.
    pub airspace: Option<Vec<u8>>,
    /// Obstacles: the text of the FAA Digital Obstacle File, `DOF.DAT`.
    pub obstacles: Option<Vec<u8>>,
    /// Terrain heights.
    pub terrain: Option<Arc<dyn TerrainHeights>>,
    /// The date magnetic variation is worked out for, seconds from 1970. The default is the
    /// first day of the airports' cycle.
    pub date_unix_s: Option<i64>,
}

impl Default for Parts {
    fn default() -> Self {
        Self {
            airports: Arc::clone(sim_scenery::builtin_airport_database()),
            waypoints: None,
            waypoint_cycle: None,
            procedures: None,
            service_levels: None,
            airspace: None,
            obstacles: None,
            terrain: None,
            date_unix_s: None,
        }
    }
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let size = |part: &Option<Vec<u8>>| part.as_ref().map(Vec::len);
        f.debug_struct("Parts")
            .field("airports", &self.airports.len())
            .field("waypoint_bytes", &size(&self.waypoints))
            .field("waypoint_cycle", &self.waypoint_cycle)
            .field("procedure_bytes", &size(&self.procedures))
            .field("service_level_bytes", &size(&self.service_levels))
            .field("airspace_bytes", &size(&self.airspace))
            .field("obstacle_bytes", &size(&self.obstacles))
            .field("terrain", &self.terrain.is_some())
            .field("date_unix_s", &self.date_unix_s)
            .finish()
    }
}

impl Parts {
    /// Finds the parts in `directories`: each is taken from the first directory that has
    /// it. A file that is missing or unreadable is logged and left out.
    #[must_use]
    pub fn find(directories: &[PathBuf]) -> Self {
        let waypoints = take(directories, WAYPOINTS);
        Self {
            waypoint_cycle: waypoints.as_ref().and_then(|(path, _)| cycle_beside(path)),
            waypoints: waypoints.map(|(_, bytes)| bytes),
            procedures: take(directories, PROCEDURES).map(|(_, bytes)| bytes),
            service_levels: take(directories, SERVICE_LEVELS).map(|(_, bytes)| bytes),
            airspace: take(directories, AIRSPACE).map(|(_, bytes)| bytes),
            obstacles: take(directories, OBSTACLES).map(|(_, bytes)| bytes),
            ..Self::default()
        }
    }

    /// The names of the files [`find`](Self::find) looks for, the manifests included.
    #[must_use]
    pub fn file_names() -> Vec<String> {
        [WAYPOINTS, PROCEDURES, SERVICE_LEVELS, AIRSPACE, OBSTACLES]
            .into_iter()
            .chain(MANIFESTS)
            .map(str::to_owned)
            .collect()
    }

    /// The files [`find`](Self::find) would read in `directories`: gathered in one
    /// directory of another device, they make the same parts there.
    #[must_use]
    pub fn files(directories: &[PathBuf]) -> Vec<PathBuf> {
        let first = |name: &str| {
            let mut paths = directories.iter().map(|directory| directory.join(name));
            paths.find(|path| path.is_file())
        };
        let packs = [WAYPOINTS, PROCEDURES, SERVICE_LEVELS, AIRSPACE, OBSTACLES];
        let mut files: Vec<PathBuf> = packs.into_iter().filter_map(first).collect();
        let beside = first(WAYPOINTS).and_then(|path| Some(path.parent()?.to_owned()));
        files.extend(beside.into_iter().flat_map(|directory| {
            let manifests = MANIFESTS.map(|name| directory.join(name));
            manifests.into_iter().filter(|path| path.is_file())
        }));
        files
    }

    /// These parts with the obstacle file at `path`.
    ///
    /// # Errors
    ///
    /// The file cannot be read.
    pub fn with_obstacle_file(self, path: &Path) -> Result<Self, NavDataError> {
        Ok(Self {
            obstacles: Some(read(path)?),
            ..self
        })
    }

    /// These parts with a source of terrain heights.
    #[must_use]
    pub fn with_terrain(self, terrain: impl TerrainHeights + 'static) -> Self {
        Self {
            terrain: Some(Arc::new(terrain)),
            ..self
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, NavDataError> {
    std::fs::read(path).map_err(|source| NavDataError::Read {
        path: path.to_owned(),
        source,
    })
}

/// The first readable file called `name`, with where it was.
fn take(directories: &[PathBuf], name: &str) -> Option<(PathBuf, Vec<u8>)> {
    let paths = directories.iter().map(|directory| directory.join(name));
    for path in paths.filter(|path| path.is_file()) {
        match read(&path) {
            Ok(bytes) => {
                tracing::info!(path = %path.display(), bytes = bytes.len(), "navigation data");
                return Some((path, bytes));
            }
            Err(error) => {
                tracing::warn!(error = &error as &dyn std::error::Error, "navigation data");
            }
        }
    }
    tracing::warn!(name, ?directories, "navigation data not found");
    None
}

/// The cycle the manifest in the directory of `pack` names.
fn cycle_beside(pack: &Path) -> Option<String> {
    let directory = pack.parent()?;
    MANIFESTS.iter().find_map(|name| {
        let text = std::fs::read(directory.join(name)).ok()?;
        let manifest: serde_json::Value = serde_json::from_slice(&text).ok()?;
        Some(manifest.get("airac_code")?.as_str()?.to_owned())
    })
}
