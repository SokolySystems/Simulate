//! The memory card: the files on it, and reading and writing them. The avionics have no
//! files of their own: they ask for a job, and the host does it and tells how it went.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::Fms;
use super::file::{self, FileFault};
use crate::navdata::{NavDb, NavPoint};
use crate::refusal::{PlanRefusal, Refusal};

/// How the name of a flight plan file ends.
const PLAN_END: &str = ".fpl";
/// How the name of a file of waypoints ends.
const POINTS_END: &str = ".gpx";

/// What the host is asked to do with the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardJob {
    /// Read the file of a name and send its text.
    Read(String),
    /// Write a file: [`Fms::card_text`] has what goes into it.
    Write {
        /// Its name.
        name: String,
        /// What it is to hold.
        what: CardFile,
    },
}

/// What a file is written from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardFile {
    /// The stored flight plan at the index.
    Plan(usize),
    /// The stored waypoints.
    Points,
}

/// How the last job ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardOutcome {
    /// A file was read.
    Imported {
        /// The title of the flight plan it had.
        plan: Option<String>,
        /// User waypoints stored.
        stored: usize,
        /// User waypoints left out, since one of the name is stored at another place.
        kept: usize,
    },
    /// The file of a name was written.
    Exported(String),
    /// What the file held could not be used.
    BadFile(FileFault),
    /// The memory has no room for what the file held.
    MemoryFull,
    /// The card could not be read or written.
    CardFault,
}

/// The card.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Card {
    /// The names of the files on it; none without a card.
    pub files: Option<Vec<String>>,
    /// What the host is to do.
    pub job: Option<CardJob>,
    /// How the last job ended, until the pilot has seen it.
    pub outcome: Option<CardOutcome>,
}

/// Works the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardCommand {
    /// The host: a card with these files is in the unit.
    Inserted(Vec<String>),
    /// The host: there is no card.
    Removed,
    /// The host: the text of the file that was to be read.
    Text(String),
    /// The host: the file was written.
    Written,
    /// The host: the job could not be done.
    Failed,
    /// Stores the flight plan of a file, or the waypoints of one.
    Import(String),
    /// Writes a stored flight plan to a file.
    ExportPlan(usize),
    /// Writes the stored waypoints to a file.
    ExportPoints,
    /// The pilot has seen how the job ended.
    Seen,
}

fn ends(name: &str, end: &str) -> bool {
    name.to_lowercase().ends_with(end)
}

impl Card {
    /// The flight plan files on the card.
    pub fn plans(&self) -> impl Iterator<Item = &String> {
        self.files
            .iter()
            .flatten()
            .filter(|name| ends(name, PLAN_END))
    }

    /// The files of waypoints on the card.
    pub fn points(&self) -> impl Iterator<Item = &String> {
        self.files
            .iter()
            .flatten()
            .filter(|name| ends(name, POINTS_END))
    }

    /// Takes on a job.
    fn begin(&mut self, job: CardJob) -> Result<(), Refusal> {
        if self.files.is_none() {
            return Err(PlanRefusal::NoCard.into());
        }
        if self.job.is_some() {
            return Err(PlanRefusal::CardBusy.into());
        }
        self.outcome = None;
        self.job = Some(job);
        Ok(())
    }

    /// A name for a new file that no file on the card has.
    fn free_name(&self, title: &str, end: &str) -> String {
        let letters = title.chars().map(|letter| match letter {
            letter if letter.is_ascii_alphanumeric() || letter == '-' => letter,
            _ => '_',
        });
        let stem: String = letters.take(24).collect();
        let taken = |name: &str| {
            let mut files = self.files.iter().flatten();
            files.any(|known| known.eq_ignore_ascii_case(name))
        };
        let plain = format!("{stem}{end}");
        let numbered = (2_u32..).map(|number| format!("{stem}_{number}{end}"));
        let mut names = core::iter::once(plain).chain(numbered);
        names.find(|name| !taken(name)).unwrap_or_default()
    }
}

impl Fms {
    pub(super) fn card_command(
        &mut self,
        command: CardCommand,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        match command {
            CardCommand::Inserted(files) => self.card.files = Some(files),
            CardCommand::Removed => {
                self.card.files = None;
                if self.card.job.take().is_some() {
                    self.card.outcome = Some(CardOutcome::CardFault);
                }
            }
            CardCommand::Text(text) => match self.card.job.take() {
                Some(CardJob::Read(name)) => {
                    let outcome = self.import(&name, &text, db);
                    self.card.outcome = Some(outcome);
                }
                other => self.card.job = other,
            },
            CardCommand::Written => match self.card.job.take() {
                Some(CardJob::Write { name, .. }) => {
                    let files = self.card.files.get_or_insert_default();
                    if !files.contains(&name) {
                        files.push(name.clone());
                    }
                    self.card.outcome = Some(CardOutcome::Exported(name));
                }
                other => self.card.job = other,
            },
            CardCommand::Failed => {
                if self.card.job.take().is_some() {
                    self.card.outcome = Some(CardOutcome::CardFault);
                }
            }
            CardCommand::Import(name) => {
                let known = self.card.files.as_ref().is_none_or(|f| f.contains(&name));
                known.then_some(()).ok_or(Refusal::NoSuchItem)?;
                self.card.begin(CardJob::Read(name))?;
            }
            CardCommand::ExportPlan(index) => {
                let plan = self.stored.get(index).ok_or(Refusal::NoSuchPlan)?;
                let name = self.card.free_name(&plan.title(), PLAN_END);
                let what = CardFile::Plan(index);
                self.card.begin(CardJob::Write { name, what })?;
            }
            CardCommand::ExportPoints => {
                let name = self.card.free_name("waypoints", POINTS_END);
                let what = CardFile::Points;
                self.card.begin(CardJob::Write { name, what })?;
            }
            CardCommand::Seen => self.card.outcome = None,
        }
        Ok(())
    }

    /// The text of the file to be written; nothing when none is, or when what it was to hold
    /// has been deleted.
    #[must_use]
    pub fn card_text(&self) -> Option<String> {
        match self.card.job {
            Some(CardJob::Write { what, .. }) => match what {
                CardFile::Plan(index) => self.stored.get(index).map(file::write_plan),
                CardFile::Points => Some(file::write_points(&self.user_points)),
            },
            _ => None,
        }
    }

    /// Stores what a file holds, all of it or nothing.
    fn import(&mut self, name: &str, text: &str, db: &dyn NavDb) -> CardOutcome {
        let read = if ends(name, POINTS_END) {
            file::read_points(text).map(|points| (None, points))
        } else {
            file::read_plan(text, db).map(|file| (Some(file.plan), file.points))
        };
        let (plan, points) = match read {
            Ok(read) => read,
            Err(fault) => return CardOutcome::BadFile(fault),
        };
        let before = self.user_points.clone();
        let (count, title) = (points.len(), plan.as_ref().map(super::FlightPlan::title));
        let stored = points.into_iter().try_fold(0_usize, |stored, point| {
            Some(stored.saturating_add(usize::from(self.import_point(point)?)))
        });
        let kept = plan.map_or(Ok(()), |plan| self.keep(plan));
        match (stored, kept) {
            (Some(stored), Ok(())) => CardOutcome::Imported {
                plan: title,
                stored,
                kept: count.saturating_sub(stored),
            },
            _ => {
                self.user_points = before;
                CardOutcome::MemoryFull
            }
        }
    }

    /// Stores a waypoint of a file. Tells whether it is stored now: one that is stored at
    /// another place under its name stays as it is. Nothing when the memory is full.
    fn import_point(&mut self, mut point: NavPoint) -> Option<bool> {
        /// Two places closer than this are one, nautical miles.
        const SAME_NM: f64 = 0.01;
        if point.ident.is_empty() {
            point.ident = self.free_name();
        }
        let known = self.user_points.iter().find(|p| p.ident == point.ident);
        if let Some(known) = known {
            return Some(known.at.distance_nm(point.at) < SAME_NM);
        }
        if self.user_points.len() >= super::MAX_USER {
            return None;
        }
        self.user_points.push(point);
        Some(true)
    }
}

impl CardOutcome {
    /// What the pilot is told.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Imported { plan, stored, kept } => {
                let mut told = match plan {
                    Some(title) => format!("Flight plan {title} imported"),
                    None => format!("{stored} user waypoints imported"),
                };
                if *kept > 0 {
                    told.push_str(&format!("\n{kept} left out: another waypoint has the name"));
                }
                told
            }
            Self::Exported(name) => format!("Exported to {name}"),
            Self::BadFile(fault) => format!("Import failed\n{}", fault.message()),
            Self::MemoryFull => "Import failed\nThe memory is full".to_owned(),
            Self::CardFault => "The memory card cannot be used".to_owned(),
        }
    }
}
