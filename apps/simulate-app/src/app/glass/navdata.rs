//! The panel's navigation data, read from the disk beside the flight.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use sim3x_navdata::{Parts, Sim3xNavDb};
use tracing::{info, warn};

use super::GlassExchange;
use crate::flight::Flight;

/// Environment variable naming the directories the navigation data and charts are read from.
pub(crate) const NAVDATA_ENV: &str = "SIMULATE_NAVDATA_DIR";

/// How far the reading has come.
#[derive(Default)]
pub(super) enum Loading {
    /// It has not begun.
    #[default]
    Waiting,
    /// A thread reads it.
    Reading(Receiver<Sim3xNavDb>),
    /// It is with the flight, or there is none.
    Done,
}

impl GlassExchange {
    /// Has the navigation data read when an aircraft with the panel is first flown, and
    /// hands it over once that is done.
    pub(super) fn load_navdata(&mut self, flight: &mut Flight) {
        match &self.navdata {
            Loading::Waiting if flight.glass().is_some() => {
                self.navdata = begin(flight);
            }
            Loading::Reading(database) => match database.try_recv() {
                Ok(database) => {
                    info!("the panel's navigation data is loaded");
                    flight.load_glass_database(Arc::new(database));
                    self.navdata = Loading::Done;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.navdata = Loading::Done,
            },
            Loading::Waiting | Loading::Done => {}
        }
    }
}

fn begin(flight: &Flight) -> Loading {
    let directories = directories();
    if directories.is_empty() {
        warn!("no navigation data on this disk; the panel knows only the built-in airports");
        return Loading::Done;
    }
    let (done, database) = channel();
    let ground = flight.with_ground(Parts::default());
    let reading = std::thread::Builder::new()
        .name("panel navdata".to_owned())
        .spawn(move || {
            let mut parts = Parts::find(&directories);
            parts.terrain = ground.terrain;
            // The app may have closed meanwhile, and then nobody waits for it.
            done.send(Sim3xNavDb::from_parts_that_read(parts)).ok();
        });
    match reading {
        Ok(_) => Loading::Reading(database),
        Err(error) => {
            warn!(%error, "the panel's navigation data cannot be read");
            Loading::Done
        }
    }
}

/// The directories to look for navigation data and charts in, the first the most trusted: those the user named, the ones
/// this workspace prepares for the tablet, and the newest cycle built beside it.
pub(crate) fn directories() -> Vec<PathBuf> {
    let named = std::env::var_os(NAVDATA_ENV).unwrap_or_default();
    let mut directories: Vec<PathBuf> = std::env::split_paths(&named).collect();
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    directories.push(workspace.join("target/ipad-bundle-resources"));
    if let Some(home) = std::env::var_os("HOME") {
        directories.extend(newest_cycle(&PathBuf::from(home)));
    }
    directories.retain(|directory| directory.is_dir());
    directories
}

fn newest_cycle(home: &std::path::Path) -> Option<PathBuf> {
    let cycles = std::fs::read_dir(home.join("Flightbag/dist/cycles")).ok()?;
    let cycles = cycles.filter_map(|cycle| Some(cycle.ok()?.path()));
    cycles.filter(|cycle| cycle.is_dir()).max()
}
