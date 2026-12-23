//! Obstacles, from the text form of the FAA Digital Obstacle File.
//!
//! The columns are those of the daily file's published description: latitude 36-47,
//! longitude 49-61, height above ground 84-88, top above mean sea level 90-94, lighting 96,
//! the last action on the record 119.

#[cfg(test)]
mod tests;

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Edition, Obstacle};

use crate::editions;
use crate::error::NavDataError;
use crate::grid::{Bounds, Grid, keep_nearest};

/// The obstacles of a file.
#[derive(Debug, Clone, Default)]
pub(crate) struct Obstacles {
    obstacles: Vec<Obstacle>,
    grid: Grid,
    /// The day the file was current, as its first line writes it.
    as_of: String,
}

impl Obstacles {
    /// Reads a file.
    pub(crate) fn read(text: &[u8]) -> Result<Self, NavDataError> {
        let lines = || text.split(|byte| *byte == b'\n');
        let obstacles: Vec<Obstacle> = lines().filter_map(record).collect();
        if obstacles.is_empty() {
            return Err(NavDataError::Obstacles {
                lines: lines().count(),
            });
        }
        let header = lines().next().unwrap_or_default();
        Ok(Self {
            grid: Grid::new((0_u32..).zip(obstacles.iter().map(|obstacle| obstacle.at))),
            obstacles,
            as_of: String::from_utf8_lossy(header)
                .trim()
                .trim_start_matches("CURRENCY DATE =")
                .trim()
                .to_owned(),
        })
    }

    /// How many there are.
    pub(crate) fn len(&self) -> usize {
        self.obstacles.len()
    }

    /// The obstacles within `radius_nm` of `near`, nearest first.
    pub(crate) fn near(&self, near: LatLon, radius_nm: f64) -> Vec<Obstacle> {
        let get = |item: u32| self.obstacles.get(item as usize);
        let mut found: Vec<(f64, u32)> = self
            .grid
            .about(&Bounds::around(near, radius_nm))
            .filter_map(|item| Some((get(item)?.at.distance_nm(near), item)))
            .filter(|(distance, _)| *distance <= radius_nm)
            .collect();
        keep_nearest(&mut found, usize::MAX);
        found
            .iter()
            .filter_map(|(_, item)| get(*item).copied())
            .collect()
    }

    /// The file is issued by date and belongs to no cycle.
    pub(crate) fn edition(&self) -> Edition {
        editions::of_day("Obstacles", &self.as_of)
    }
}

/// The obstacle a line describes; a heading describes none.
fn record(line: &[u8]) -> Option<Obstacle> {
    let height_ft = number(line, 84, 88)?;
    let top_msl_ft = number(line, 90, 94)?;
    let [lighting] = *columns(line, 96, 96)? else {
        return None;
    };
    // A record stays in the file after its obstacle is gone.
    if columns(line, 119, 119) == Some(b"D") || height_ft <= 0.0 {
        return None;
    }
    Some(Obstacle {
        at: LatLon::new(
            angle(line, [36, 37, 39, 40, 42, 46], *b"NS", 90.0)?,
            angle(line, [49, 51, 53, 54, 56, 60], *b"EW", 180.0)?,
        ),
        top_msl_ft,
        height_ft,
        lighted: !matches!(lighting, b'N' | b'U' | b' '),
    })
}

/// Degrees, minutes and seconds between the columns `at`, then a letter for the half of
/// the world: the first of `halves` is positive.
fn angle(line: &[u8], at: [usize; 6], halves: [u8; 2], most: f64) -> Option<f64> {
    let [d0, d1, m0, m1, s0, s1] = at;
    let size =
        number(line, d0, d1)? + number(line, m0, m1)? / 60.0 + number(line, s0, s1)? / 3_600.0;
    let [half] = *columns(line, s1 + 1, s1 + 1)? else {
        return None;
    };
    let sign = match halves.iter().position(|letter| *letter == half)? {
        0 => 1.0,
        _ => -1.0,
    };
    (size <= most).then_some(sign * size)
}

fn number(line: &[u8], first: usize, last: usize) -> Option<f64> {
    let text = std::str::from_utf8(columns(line, first, last)?).ok()?;
    text.trim()
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
}

/// The columns `first` to `last`, counted from one as the file's description counts them.
fn columns(line: &[u8], first: usize, last: usize) -> Option<&[u8]> {
    line.get(first.checked_sub(1)?..last)
}
