//! What a panel on another device is sent: the avionics, and the ground around the aircraft.
//!
//! The device has the navigation database, but not the simulator's terrain. A [`Survey`]
//! takes heights from it around the aircraft, coarser with the distance, and the panel's
//! terrain page and hazard shading draw from the [`Ground`] it makes.

use serde::{Deserialize, Serialize};
use sim3x::Suite;
use sim3x::aircraft::c172s;
use sim3x::earth::LatLon;

/// Rows and columns of a sheet.
const SIDE: usize = 64;
/// How far each sheet reaches from the aircraft, nautical miles, the finest first.
const REACH_NM: [f64; 3] = [8.0, 40.0, 200.0];
/// A sheet is made again once the aircraft has come this part of its reach.
const MOVED: f64 = 0.1;
/// Rows surveyed at a time, few enough to be no burden on a frame.
const ROWS: usize = 8;
/// A height nobody knows, feet.
const UNKNOWN: i16 = i16::MIN;

/// What a simulator sends, borrowed from where it is.
#[derive(Debug, Serialize)]
pub struct Published<'a> {
    /// The avionics.
    pub suite: &'a Suite,
    /// The ground around the aircraft.
    pub ground: &'a Ground,
}

/// The same as it arrives.
#[derive(Debug, Clone, Deserialize)]
pub struct Received {
    /// The avionics.
    pub suite: Box<Suite>,
    /// The ground around the aircraft.
    pub ground: Ground,
}

/// The avionics as they are switched on, to tell from both ends whether they mean the same
/// by what they send.
#[must_use]
pub fn specimen() -> impl Serialize {
    (Suite::new(c172s("N642SP")), Ground::default(), REACH_NM)
}

/// Terrain heights around a place, in sheets.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ground {
    sheets: Vec<Sheet>,
}

/// Heights at the middles of a square of cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Sheet {
    centre: LatLon,
    reach_nm: f64,
    /// Above mean sea level, feet, by row from the south-west corner.
    heights_ft: Vec<i16>,
}

impl Ground {
    /// The height of the ground at `at` above mean sea level, feet, from the finest sheet
    /// that knows it.
    #[must_use]
    pub fn height_ft(&self, at: LatLon) -> Option<f64> {
        self.sheets.iter().find_map(|sheet| sheet.height_ft(at))
    }
}

impl Sheet {
    const fn blank(centre: LatLon, reach_nm: f64) -> Self {
        Self {
            centre,
            reach_nm,
            heights_ft: Vec::new(),
        }
    }

    /// The south-west corner, and the height and width of a cell, degrees.
    fn cells(&self) -> (LatLon, [f64; 2]) {
        let tall = self.reach_nm / 60.0;
        let wide = tall / self.centre.lat_deg.to_radians().cos().max(0.05);
        let corner = LatLon::new(self.centre.lat_deg - tall, self.centre.lon_deg - wide);
        (corner, [tall, wide].map(|half| 2.0 * half / SIDE as f64))
    }

    fn middle(&self, row: usize, column: usize) -> LatLon {
        let (corner, [tall, wide]) = self.cells();
        LatLon::new(
            corner.lat_deg + (row as f64 + 0.5) * tall,
            corner.lon_deg + (column as f64 + 0.5) * wide,
        )
    }

    fn height_ft(&self, at: LatLon) -> Option<f64> {
        let (corner, [tall, wide]) = self.cells();
        let row = (at.lat_deg - corner.lat_deg) / tall;
        let column = (at.lon_deg - corner.lon_deg) / wide;
        let inside = 0.0..SIDE as f64;
        if !inside.contains(&row) || !inside.contains(&column) {
            return None;
        }
        let height = *self.heights_ft.get(row as usize * SIDE + column as usize)?;
        (height != UNKNOWN).then(|| f64::from(height))
    }
}

/// Takes the heights around an aircraft as it flies.
#[derive(Debug, Default)]
pub struct Survey {
    ground: Ground,
    /// The sheet being made, and its place among them.
    draft: Option<(usize, Sheet)>,
    /// Which sheet has its turn when none is due for the aircraft having moved.
    turn: usize,
}

impl Survey {
    /// The ground as far as it is known.
    #[must_use]
    pub const fn ground(&self) -> &Ground {
        &self.ground
    }

    /// Goes on by a few rows for an aircraft at `at`, over ground whose height,
    /// feet above mean sea level, `height_ft` knows. A sheet takes the place of the one
    /// before when all of it is there.
    pub fn go_on(&mut self, at: LatLon, height_ft: impl Fn(LatLon) -> Option<f64>) {
        let (place, mut sheet) = self.draft.take().unwrap_or_else(|| self.next(at));
        let row = sheet.heights_ft.len() / SIDE;
        for row in row..(row + ROWS).min(SIDE) {
            for column in 0..SIDE {
                let height = height_ft(sheet.middle(row, column));
                let feet =
                    height.map_or(UNKNOWN, |ft| ft.clamp(-32_000.0, 32_000.0).round() as i16);
                sheet.heights_ft.push(feet);
            }
        }
        if sheet.heights_ft.len() < SIDE * SIDE {
            self.draft = Some((place, sheet));
            return;
        }
        match self.ground.sheets.get_mut(place) {
            Some(before) => *before = sheet,
            None => self.ground.sheets.push(sheet),
        }
    }

    /// The sheet to make next: a missing one, then one the aircraft is no longer in the
    /// middle of, then each in turn, since the simulator learns more of its terrain.
    fn next(&mut self, at: LatLon) -> (usize, Sheet) {
        let sheets = &self.ground.sheets;
        let due = REACH_NM.iter().enumerate().position(|(place, reach)| {
            sheets
                .get(place)
                .is_none_or(|sheet| sheet.centre.distance_nm(at) > reach * MOVED)
        });
        let place = due.unwrap_or_else(|| {
            self.turn = (self.turn + 1) % REACH_NM.len();
            self.turn
        });
        let reach_nm = REACH_NM.get(place).copied().unwrap_or(REACH_NM[0]);
        (place, Sheet::blank(at, reach_nm))
    }
}
