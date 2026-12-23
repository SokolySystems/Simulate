//! The data-link weather receiver: airport reports and a precipitation picture, broadcast
//! by ground stations that observe the simulated weather.
//!
//! A broadcast arrives a piece at a time, one airport or one row of the picture each step
//! of the avionics, so that observing the weather never holds the simulation up.

mod report;
mod traffic;

pub(crate) use traffic::{receiver, transponding};

use sim_atmosphere::AtmosphereField;
use sim_geo::{Geodetic, UtcTime};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};
use sim3x_avionics::sensed::{Metar, Precipitation, Weather};

/// Seconds between two broadcasts.
const EVERY_S: f64 = 120.0;
/// Cells of the picture in a row, and rows.
const CELLS: u16 = 48;
const CELL_DEG: f64 = 0.05;
/// Height the radar picture is taken at, feet above mean sea level.
const RADAR_FT: f64 = 5_000.0;
const DBZ_PER_LEVEL: f64 = 5.0;
/// Reflectivity of rain that reaches the ground.
const LEAST_DBZ: f64 = 10.0;
const REPORTS: usize = 24;
/// An airport with a runway this long reports its weather, as one with a tower does.
const REPORTING_RUNWAY_FT: f64 = 4_800.0;

/// The receiver: what it holds, and the broadcast coming in.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DataLink {
    heard: Weather,
    heard_utc_s: f64,
    incoming: Option<Incoming>,
}

/// A broadcast partly received.
#[derive(Debug, Clone, PartialEq)]
struct Incoming {
    since_utc_s: f64,
    picture: Precipitation,
    stations: Vec<NavPoint>,
    metars: Vec<Metar>,
}

impl DataLink {
    /// Receives the next piece of the broadcast at `at`, and gives what the receiver holds
    /// at `utc_s`. Nothing is held before the first broadcast is complete.
    pub(crate) fn listen(
        &mut self,
        at: LatLon,
        utc_s: f64,
        air: &dyn AtmosphereField,
        db: &dyn NavDb,
    ) -> Option<Weather> {
        let due = self.heard_utc_s == 0.0 || (utc_s - self.heard_utc_s).abs() >= EVERY_S;
        if self.incoming.is_none() && due {
            self.incoming = Some(Incoming::tune(at, utc_s, db));
        }
        if let Some(incoming) = &mut self.incoming
            && incoming.receive(utc_s, air)
            && let Some(done) = self.incoming.take()
        {
            self.heard_utc_s = done.since_utc_s;
            self.heard = Weather {
                metars: done.metars,
                advisories: Vec::new(),
                precipitation: Some(done.picture),
            };
        }
        (self.heard_utc_s > 0.0).then(|| self.aged(utc_s))
    }

    /// What is held, with its ages at `utc_s`.
    fn aged(&self, utc_s: f64) -> Weather {
        let mut weather = self.heard.clone();
        let since_min = (utc_s - self.heard_utc_s).max(0.0) / 60.0;
        for metar in &mut weather.metars {
            metar.age_min += since_min;
        }
        if let Some(picture) = &mut weather.precipitation {
            picture.age_min += since_min;
        }
        weather
    }
}

impl Incoming {
    fn tune(at: LatLon, utc_s: f64, db: &dyn NavDb) -> Self {
        // Cells lie on a grid fixed to the ground, so a new picture covers the old one.
        let corner = |deg: f64| (deg / CELL_DEG).floor() * CELL_DEG;
        let half = f64::from(CELLS) * CELL_DEG / 2.0;
        let stations = db
            .nearest(PointKind::Airport, at, REPORTS * 4)
            .into_iter()
            .filter(|field| {
                field.towered
                    || field
                        .longest_runway_ft
                        .is_some_and(|length| length >= REPORTING_RUNWAY_FT)
            })
            .take(REPORTS)
            .collect();
        Self {
            since_utc_s: utc_s,
            picture: Precipitation {
                south_west: LatLon::new(corner(at.lat_deg - half), corner(at.lon_deg - half)),
                cell_lon_deg: CELL_DEG,
                cell_lat_deg: CELL_DEG,
                columns: CELLS,
                levels: Vec::with_capacity(usize::from(CELLS) * usize::from(CELLS)),
                age_min: 0.0,
            },
            stations,
            metars: Vec::new(),
        }
    }

    /// Receives one piece, and says whether it was the last.
    fn receive(&mut self, utc_s: f64, air: &dyn AtmosphereField) -> bool {
        let utc = UtcTime::from_unix_seconds(utc_s);
        let cells = usize::from(CELLS);
        if self.picture.levels.len() < cells * cells {
            let row = self.picture.levels.len() / cells;
            let from = self.picture.south_west;
            let middle = |index: f64| (index + 0.5) * CELL_DEG;
            let lat_deg = from.lat_deg + middle(row as f64);
            let levels = (0..CELLS).map(|column| {
                let lon_deg = from.lon_deg + middle(f64::from(column));
                let at = Geodetic::from_degrees(lat_deg, lon_deg, RADAR_FT / FEET_PER_METRE);
                let dbz = air
                    .sample(&at, utc)
                    .map_or(0.0, |sample| sample.weather.radar_reflectivity_dbz);
                level(dbz)
            });
            self.picture.levels.extend(levels);
            return false;
        }
        if let Some(station) = self.stations.pop() {
            self.metars.extend(report::observe(&station, utc, air));
        }
        self.stations.is_empty()
    }
}

/// The picture's level of a reflectivity; none for what does not reach the ground.
fn level(dbz: f64) -> u8 {
    if dbz < LEAST_DBZ {
        0
    } else {
        (dbz / DBZ_PER_LEVEL).round().min(f64::from(u8::MAX)) as u8
    }
}
