//! What can be wrong with the data a database is built from.

use std::path::PathBuf;

/// Data that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum NavDataError {
    /// A file could not be read.
    #[error("reading {path} failed")]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// The waypoint pack is not one, or is cut short.
    #[error("the waypoint pack of {bytes} bytes is not a readable SIMWPT pack")]
    Waypoints {
        /// Its size.
        bytes: usize,
    },
    /// The procedure pack is not one, or is cut short.
    #[error("the procedure pack of {bytes} bytes is not a readable FBCIFP01 pack")]
    Procedures {
        /// Its size.
        bytes: usize,
    },
    /// The airspace archive is damaged.
    #[error("the airspace archive is not readable: {detail}")]
    Airspace {
        /// What was wrong, and where.
        detail: String,
    },
    /// The obstacle file holds no obstacle.
    #[error("none of the {lines} lines of the obstacle file is an obstacle record")]
    Obstacles {
        /// Lines it has.
        lines: usize,
    },
    /// The service-level file holds no approach.
    #[error("none of the {lines} lines of the procedure text file is an approach record")]
    ServiceLevels {
        /// Lines it has.
        lines: usize,
    },
    /// The service levels are of another cycle than the procedures. An approach may have
    /// lost its glidepath since.
    #[error("the service levels are of cycle {levels:?} but the procedures of {procedures:?}")]
    ServiceLevelCycle {
        /// The cycle of the service levels.
        levels: String,
        /// The cycle of the procedures.
        procedures: String,
    },
}
