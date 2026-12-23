//! Flight data logging: a file of comma-separated values for each time the power comes on,
//! with a row a second.

#[cfg(test)]
mod tests;

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use sim3x_avionics::Suite;

/// Files a folder holds.
pub const FILES: u16 = 1_000;
/// Seconds between two rows.
const EVERY_S: f64 = 1.0;

/// Why flight data was not logged.
#[derive(Debug, thiserror::Error)]
pub enum DataLogError {
    /// The folder holds as many files as it can.
    #[error("{} holds {FILES} data files already", .0.display())]
    Full(PathBuf),
    /// A file could not be begun.
    #[error("beginning the data file {}", path.display())]
    Begin {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// A row could not be written.
    #[error("writing the row of second {second:.0} to the data file")]
    Write {
        /// Seconds since the avionics had power.
        second: f64,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}

/// Logs the flight data of the avionics it is shown to files in a folder.
#[derive(Debug)]
pub struct DataLog {
    folder: PathBuf,
    /// The file, and the uptime of the avionics at its last row.
    open: Option<(File, f64)>,
}

impl DataLog {
    /// Logs to `folder`, which must exist.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self { folder, open: None }
    }

    /// Writes a row of `suite` if a second has gone since the last. Avionics whose power has
    /// just come on begin a file of their own.
    ///
    /// # Errors
    ///
    /// The folder is full, or a file cannot be written.
    pub fn step_blocking(&mut self, suite: &Suite) -> Result<(), DataLogError> {
        let now_s = suite.sensed.uptime_s;
        let row = match &self.open {
            Some((_, last_s)) if (0.0..EVERY_S).contains(&(now_s - last_s)) => return Ok(()),
            Some((_, last_s)) if now_s >= *last_s => suite.log_row().line(),
            _ => {
                let row = suite.log_row();
                self.open = Some((self.begin_blocking()?, now_s));
                format!("{}\n{}", row.header(), row.line())
            }
        };
        if let Some((file, last_s)) = &mut self.open {
            *last_s = now_s;
            writeln!(file, "{row}").map_err(|source| DataLogError::Write {
                second: now_s,
                source,
            })?;
        }
        Ok(())
    }

    /// Begins the file with the first number that is free.
    fn begin_blocking(&self) -> Result<File, DataLogError> {
        for number in 1..=FILES {
            let path = self.folder.join(format!("log_{number:04}.csv"));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok(file),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(source) => return Err(DataLogError::Begin { path, source }),
            }
        }
        Err(DataLogError::Full(self.folder.clone()))
    }
}
