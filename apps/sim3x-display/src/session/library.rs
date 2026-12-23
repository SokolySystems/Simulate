//! The navigation data and the ground a linked panel looks things up in.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, PoisonError, RwLock};

use sim_glass_link::{Fetched, Station};
use sim3x::earth::LatLon;
use sim3x::navdata::NavDb;
use sim3x_navdata::{Parts, Sim3xNavDb};
use sim3x_panel::Ground;
use tracing::{info, warn};

/// What has been read of the files in the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// Nothing, or something else than is there now.
    Not,
    /// They are being read, or have been.
    Begun,
}

/// The database of the simulator that is shown, from a copy of its files.
pub(super) struct Library {
    folder: PathBuf,
    ground: Arc<RwLock<Ground>>,
    database: Sim3xNavDb,
    read: Read,
    reading: Option<Receiver<Sim3xNavDb>>,
}

impl Library {
    /// The airports embedded in the program, until more has been read from `folder`.
    pub(super) fn new(folder: PathBuf) -> Self {
        let ground = Arc::default();
        Self {
            folder,
            database: Sim3xNavDb::from_parts_that_read(on(&ground, Parts::default())),
            ground,
            read: Read::Not,
            reading: None,
        }
    }

    pub(super) fn database(&self) -> &dyn NavDb {
        &self.database
    }

    /// Fetches the files of the simulator at the other end of `station`.
    pub(super) fn fetch_from<S, A>(&mut self, station: &Station<S, A>) {
        self.read = Read::Not;
        if let Err(error) = station.fetch(self.folder.clone(), Parts::file_names()) {
            warn!(%error, "the navigation data is not fetched");
        }
    }

    /// Puts the ground around the aircraft under the terrain page.
    pub(super) fn stand_on(&self, ground: Ground) {
        *self.ground.write().unwrap_or_else(PoisonError::into_inner) = ground;
    }

    /// Reads the files once they are all here.
    pub(super) fn read_when_fetched(&mut self, fetched: Fetched) {
        if self.read == Read::Begun || !fetched.complete || fetched.of == 0 {
            return;
        }
        self.read = Read::Begun;
        let (tell, reading) = channel();
        let (folder, ground) = (self.folder.clone(), Arc::clone(&self.ground));
        let thread = std::thread::Builder::new()
            .name("navigation data".to_owned())
            .spawn(move || {
                // The display may have been closed meanwhile.
                tell.send(read(&folder, &ground)).ok();
            });
        match thread {
            Ok(_) => self.reading = Some(reading),
            Err(error) => warn!(%error, "the navigation data is not read"),
        }
    }

    /// Takes a database that has been read.
    pub(super) fn step(&mut self) {
        let read = self
            .reading
            .as_ref()
            .and_then(|reading| reading.try_recv().ok());
        if let Some(database) = read {
            info!("the simulator's navigation data is loaded");
            self.database = database;
            self.reading = None;
        }
    }
}

fn read(folder: &Path, ground: &Arc<RwLock<Ground>>) -> Sim3xNavDb {
    let parts = Parts::find(&[folder.to_owned()]);
    Sim3xNavDb::from_parts_that_read(on(ground, parts))
}

/// `parts` over the ground the simulator sends.
fn on(ground: &Arc<RwLock<Ground>>, parts: Parts) -> Parts {
    let ground = Arc::clone(ground);
    parts.with_terrain(move |at: LatLon| {
        let ground = ground.read().unwrap_or_else(PoisonError::into_inner);
        ground.height_ft(at)
    })
}
