//! The weather the ground stations of the data link broadcast.

mod product;
mod report;
#[cfg(test)]
mod tests;

use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;

pub use product::WeatherProduct;
pub use report::{
    Advisory, AdvisoryKind, AirmetKind, Forecast, Intensity, Metar, Notam, PilotReport, Reported,
    SkyCover,
};

/// Values on a grid of the ground.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeatherGrid {
    /// South-west corner.
    pub south_west: LatLon,
    /// Width of a cell, degrees of longitude.
    pub cell_lon_deg: f64,
    /// Height of a cell, degrees of latitude.
    pub cell_lat_deg: f64,
    /// Cells in a row.
    pub columns: u16,
    /// The value of each cell, southern row first; zero is nothing. What the others mean is
    /// the product's.
    pub levels: Vec<u8>,
    /// Age of the picture, minutes.
    pub age_min: f64,
}

impl WeatherGrid {
    /// A cell nothing is known of.
    pub const NOT_COVERED: u8 = u8::MAX;
    /// The heaviest precipitation a radar picture tells apart.
    pub const HEAVIEST: u8 = 7;

    /// The level of a radar echo of `dbz`, as the ground stations sort them: below five
    /// nothing, and the heaviest from fifty-five on.
    #[must_use]
    pub fn radar_level(dbz: f64) -> u8 {
        let limits = [5.0, 20.0, 30.0, 40.0, 45.0, 50.0, 55.0];
        limits.iter().filter(|limit| dbz >= **limit).count() as u8
    }

    /// The value at `at`, when the grid reaches there.
    #[must_use]
    pub fn at(&self, at: LatLon) -> Option<u8> {
        let row = (at.lat_deg - self.south_west.lat_deg) / self.cell_lat_deg;
        let column = (at.lon_deg - self.south_west.lon_deg) / self.cell_lon_deg;
        let columns = f64::from(self.columns);
        if row < 0.0 || !(0.0..columns).contains(&column) {
            return None;
        }
        let index = row as usize * usize::from(self.columns) + column as usize;
        self.levels.get(index).copied()
    }
}

/// What the radars see, now and before.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RadarLoop {
    /// The newest picture, by [`WeatherGrid::radar_level`].
    pub newest: Option<WeatherGrid>,
    /// Pictures before it, the newest of them first.
    pub before: Vec<WeatherGrid>,
}

impl RadarLoop {
    /// Pictures kept besides the newest.
    const KEPT: usize = 4;
    /// Minutes between two of those kept, at least.
    const APART_MIN: f64 = 15.0;

    /// Takes a new picture. The one before it is kept when enough time lies between it and
    /// the last that was.
    pub fn receive(&mut self, picture: WeatherGrid) {
        let Some(last) = self.newest.replace(picture) else {
            return;
        };
        let apart = |kept: &WeatherGrid| kept.age_min - last.age_min >= Self::APART_MIN;
        if self.before.first().is_none_or(apart) {
            self.before.insert(0, last);
            self.before.truncate(Self::KEPT);
        }
    }

    fn each_age(&mut self, mut keep: impl FnMut(&mut f64) -> bool) {
        self.before.retain_mut(|picture| keep(&mut picture.age_min));
        if self
            .newest
            .as_mut()
            .is_some_and(|picture| !keep(&mut picture.age_min))
        {
            self.newest = None;
        }
    }
}

/// A forecast for one altitude.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeatherSlice {
    /// The altitude, feet.
    pub altitude_ft: f64,
    /// How severe it is there, as [`Intensity::level`] numbers it.
    pub severity: WeatherGrid,
    /// Where large drops below freezing are likely.
    pub large_drops: Vec<LatLon>,
}

/// The wind and the temperature forecast for one altitude over a place.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Aloft {
    /// The altitude, feet; zero is the surface.
    pub altitude_ft: f64,
    /// Where the wind comes from, true degrees.
    pub from_deg: f64,
    /// Its speed, knots.
    pub speed_kt: f64,
    /// The temperature, Celsius.
    pub temperature_c: f64,
}

/// The winds and temperatures over one place, the lowest first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AloftStation {
    /// The place.
    pub at: LatLon,
    /// What is forecast over it.
    pub levels: Vec<Aloft>,
}

/// Something that was observed at places.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Observed<T> {
    /// What was observed.
    pub of: Vec<T>,
    /// Age of the observation, minutes.
    pub age_min: f64,
}

/// What the receiver holds of the weather.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Weather {
    /// Airport reports.
    pub metars: Vec<Metar>,
    /// Airport forecasts.
    pub forecasts: Vec<Forecast>,
    /// Notices about airports.
    pub notams: Vec<Notam>,
    /// Advisories and restrictions.
    pub advisories: Vec<Advisory>,
    /// Pilots' reports.
    pub pilot_reports: Vec<PilotReport>,
    /// The precipitation the radars of the region see, fine.
    pub regional: RadarLoop,
    /// The precipitation the radars of the country see, coarse.
    pub national: RadarLoop,
    /// The forecast heights of the clouds, steps of five hundred feet.
    pub cloud_tops: Option<WeatherGrid>,
    /// The turbulence forecast, the lowest altitude first.
    pub turbulence: Observed<WeatherSlice>,
    /// The icing forecast, the lowest altitude first.
    pub icing: Observed<WeatherSlice>,
    /// Lightning strikes of the last minutes.
    pub lightning: Observed<LatLon>,
    /// Winds and temperatures aloft.
    pub aloft: Observed<AloftStation>,
}

impl Weather {
    /// The feet a step of [`Self::cloud_tops`] stands for.
    pub const TOPS_STEP_FT: f64 = 500.0;

    /// Age of the newest that is held of `product`, minutes. None when there is nothing.
    #[must_use]
    pub fn age_min(&self, product: WeatherProduct) -> Option<f64> {
        fn newest(ages: impl Iterator<Item = f64>) -> Option<f64> {
            ages.min_by(f64::total_cmp)
        }
        fn grid(grid: Option<&WeatherGrid>) -> Option<f64> {
            grid.map(|grid| grid.age_min)
        }
        fn seen<T>(observed: &Observed<T>) -> Option<f64> {
            (!observed.of.is_empty()).then_some(observed.age_min)
        }
        match product {
            WeatherProduct::RegionalRadar => grid(self.regional.newest.as_ref()),
            WeatherProduct::NationalRadar => grid(self.national.newest.as_ref()),
            WeatherProduct::CloudTops => grid(self.cloud_tops.as_ref()),
            WeatherProduct::Turbulence => seen(&self.turbulence),
            WeatherProduct::Icing => seen(&self.icing),
            WeatherProduct::Lightning => seen(&self.lightning),
            WeatherProduct::Aloft => seen(&self.aloft),
            WeatherProduct::Metar => newest(self.metars.iter().map(|m| m.age_min)),
            WeatherProduct::Taf => newest(self.forecasts.iter().map(|f| f.age_min)),
            WeatherProduct::Notam => newest(self.notams.iter().map(|n| n.age_min)),
            WeatherProduct::PilotReport => newest(self.pilot_reports.iter().map(|r| r.age_min)),
            WeatherProduct::CentreAdvisory
            | WeatherProduct::Airmet
            | WeatherProduct::Sigmet
            | WeatherProduct::FlightRestriction => newest(
                self.advisories
                    .iter()
                    .filter(|advisory| advisory.kind.product() == product)
                    .map(|advisory| advisory.age_min),
            ),
        }
    }

    /// Lets everything grow older by `minutes`.
    pub fn grow_older(&mut self, minutes: f64) {
        self.each_age(|_, age| {
            *age += minutes;
            true
        });
    }

    /// Takes away what is older than its product is good for.
    pub(crate) fn discard_expired(&mut self) {
        // An age that is no number is not one that holds.
        self.each_age(|product, age| (0.0..=product.expires_min()).contains(age));
    }

    /// Goes through the ages of everything held, and keeps what `keep` says is to be kept.
    fn each_age(&mut self, mut keep: impl FnMut(WeatherProduct, &mut f64) -> bool) {
        self.metars
            .retain_mut(|m| keep(WeatherProduct::Metar, &mut m.age_min));
        self.forecasts
            .retain_mut(|f| keep(WeatherProduct::Taf, &mut f.age_min));
        self.notams
            .retain_mut(|n| keep(WeatherProduct::Notam, &mut n.age_min));
        self.advisories
            .retain_mut(|a| keep(a.kind.product(), &mut a.age_min));
        self.pilot_reports
            .retain_mut(|r| keep(WeatherProduct::PilotReport, &mut r.age_min));
        self.regional
            .each_age(|age| keep(WeatherProduct::RegionalRadar, age));
        self.national
            .each_age(|age| keep(WeatherProduct::NationalRadar, age));
        let tops = self.cloud_tops.as_mut();
        if tops.is_some_and(|tops| !keep(WeatherProduct::CloudTops, &mut tops.age_min)) {
            self.cloud_tops = None;
        }
        if !keep(WeatherProduct::Turbulence, &mut self.turbulence.age_min) {
            self.turbulence.of.clear();
        }
        if !keep(WeatherProduct::Icing, &mut self.icing.age_min) {
            self.icing.of.clear();
        }
        if !keep(WeatherProduct::Lightning, &mut self.lightning.age_min) {
            self.lightning.of.clear();
        }
        if !keep(WeatherProduct::Aloft, &mut self.aloft.age_min) {
            self.aloft.of.clear();
        }
    }
}
