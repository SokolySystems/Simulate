//! The published charts at hand, each an archive of picture tiles on the local disk.

#[cfg(not(target_arch = "wasm32"))]
mod archive;

use sim_glass::Chart;

/// An archive of one chart's tiles, in the PMTiles format.
///
/// The engine reads it by ranges: a tile costs one read of its own bytes, however large the
/// archive is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartArchive {
    /// Address of a tile, with `{z}`, `{x}` and `{y}`.
    pub(crate) tiles: String,
    /// The coarsest and the finest zoom there are tiles for.
    pub(crate) zooms: [u8; 2],
    /// The box about every tile: west, south, east and north, in 10^-7 degrees.
    pub(crate) bounds_e7: [i32; 4],
}

/// The charts at hand: those the United States publish, as [`Chart`] names them.
///
/// A chart that is not at hand is drawn as plain dark ground, which is also what lies
/// outside a chart's coverage.
///
/// ```no_run
/// # #[cfg(not(target_arch = "wasm32"))]
/// fn sources(directories: &[std::path::PathBuf]) -> sim_glass_maps::MapSources {
///     let (charts, left_out) = sim_glass_maps::Charts::in_directories_blocking(directories);
///     for error in left_out {
///         tracing::warn!(%error, "a chart is left out");
///     }
///     sim_glass_maps::MapSources::real_world().with_charts(charts)
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Charts {
    visual: Option<ChartArchive>,
    low_enroute: Option<ChartArchive>,
    high_enroute: Option<ChartArchive>,
}

impl Charts {
    /// The same charts, with `chart` drawn from `archive`.
    #[must_use]
    pub fn with(mut self, chart: Chart, archive: ChartArchive) -> Self {
        let slot = match chart {
            Chart::Visual => &mut self.visual,
            Chart::LowEnroute => &mut self.low_enroute,
            Chart::HighEnroute => &mut self.high_enroute,
        };
        *slot = Some(archive);
        self
    }

    /// The archive `chart` is drawn from, if it is at hand.
    #[must_use]
    pub const fn get(&self, chart: Chart) -> Option<&ChartArchive> {
        match chart {
            Chart::Visual => self.visual.as_ref(),
            Chart::LowEnroute => self.low_enroute.as_ref(),
            Chart::HighEnroute => self.high_enroute.as_ref(),
        }
    }
}
