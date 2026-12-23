//! The navigation data, the charts and the ground a linked panel looks things up in.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, PoisonError, RwLock};

use sim_glass_link::{Fetched, Station};
use sim_glass_maps::Charts;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::NavDb;
use sim3x_navdata::{Parts, Sim3xNavDb};
use sim3x_panel::Ground;
use tracing::{info, warn};

/// What is being fetched. The panel is of little use without the navigation data, so the
/// much larger charts wait for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fetching {
    Nothing,
    NavData,
    Charts,
}

/// Copies of the files of the simulator that is shown, and what has been read from them.
pub(super) struct Library {
    folder: PathBuf,
    ground: Arc<RwLock<Ground>>,
    database: Sim3xNavDb,
    fetching: Fetching,
    reading: Option<Receiver<Sim3xNavDb>>,
    charts: Option<Charts>,
}

impl Library {
    /// The airports embedded in the program and the charts that were fetched before, until
    /// more has been fetched to `folder`.
    pub(super) fn new(folder: PathBuf) -> Self {
        let ground = Arc::default();
        Self {
            charts: Some(charts_blocking(&folder)),
            folder,
            database: Sim3xNavDb::from_parts_that_read(on(&ground, Parts::default())),
            ground,
            fetching: Fetching::Nothing,
            reading: None,
        }
    }

    pub(super) fn database(&self) -> &dyn NavDb {
        &self.database
    }

    /// The charts at hand, once whenever they have changed.
    pub(super) fn new_charts(&mut self) -> Option<Charts> {
        self.charts.take()
    }

    /// Fetches the files of the simulator at the other end of `station`.
    pub(super) fn fetch_from<S, A>(&mut self, station: &Station<S, A>) {
        self.fetch(station, Fetching::NavData, Parts::file_names());
    }

    fn fetch<S, A>(&mut self, station: &Station<S, A>, what: Fetching, names: Vec<String>) {
        self.fetching = what;
        if let Err(error) = station.fetch(self.folder.clone(), names) {
            warn!(%error, "the simulator's files are not fetched");
            self.fetching = Fetching::Nothing;
        }
    }

    /// What is being fetched, for a person to read, and how far it is.
    pub(super) fn fetching<S, A>(
        &self,
        station: &Station<S, A>,
    ) -> Option<(&'static str, Fetched)> {
        let what = match self.fetching {
            Fetching::Nothing => return None,
            Fetching::NavData => "Navigation data",
            Fetching::Charts => "Charts",
        };
        Some((what, station.fetched())).filter(|(_, fetched)| fetched.of > 0)
    }

    /// Puts the ground around the aircraft under the terrain page.
    pub(super) fn stand_on(&self, ground: Ground) {
        *self.ground.write().unwrap_or_else(PoisonError::into_inner) = ground;
    }

    /// Reads what has all come, and fetches what is next.
    pub(super) fn go_on<S, A>(&mut self, station: &Station<S, A>) {
        let fetched = station.fetched();
        if !fetched.complete {
            return;
        }
        match self.fetching {
            Fetching::Nothing => {}
            Fetching::NavData => {
                if fetched.of > 0 {
                    self.read();
                }
                self.fetch(station, Fetching::Charts, Charts::file_names());
            }
            Fetching::Charts => {
                self.fetching = Fetching::Nothing;
                if fetched.of > 0 {
                    self.charts = Some(charts_blocking(&self.folder));
                }
            }
        }
    }

    fn read(&mut self) {
        let (tell, reading) = channel();
        let (folder, ground) = (self.folder.clone(), Arc::clone(&self.ground));
        let thread = std::thread::Builder::new()
            .name("navigation data".to_owned())
            .spawn(move || {
                let parts = on(&ground, Parts::find(&[folder]));
                // The display may have been closed meanwhile.
                tell.send(Sim3xNavDb::from_parts_that_read(parts)).ok();
            });
        match thread {
            Ok(_) => self.reading = Some(reading),
            Err(error) => warn!(%error, "the navigation data is not read"),
        }
    }

    /// Takes a database that has been read.
    pub(super) fn step(&mut self) {
        let read = self.reading.as_ref();
        if let Some(database) = read.and_then(|reading| reading.try_recv().ok()) {
            info!("the simulator's navigation data is loaded");
            self.database = database;
            self.reading = None;
        }
    }
}

/// The charts in `folder`. Of each only a few bytes are read here.
fn charts_blocking(folder: &Path) -> Charts {
    let (charts, left_out) = Charts::in_directories_blocking(&[folder.to_owned()]);
    for error in left_out {
        warn!(%error, "a chart is left out");
    }
    charts
}

/// `parts` over the ground the simulator sends.
fn on(ground: &Arc<RwLock<Ground>>, parts: Parts) -> Parts {
    let ground = Arc::clone(ground);
    parts.with_terrain(move |at: LatLon| {
        let ground = ground.read().unwrap_or_else(PoisonError::into_inner);
        ground.height_ft(at)
    })
}
