//! The receiver of the data link: the weather the ground stations broadcast, that they see
//! in the simulated air, and the traffic.
//!
//! Every product comes when it is due, a piece at a time, so that observing the weather
//! never holds the simulation up. What no station can see in the simulated air is not
//! broadcast: advisories, restrictions, notices, pilots' reports, lightning, and the
//! forecasts of ice and turbulence.

mod aloft;
mod report;
mod scan;
mod traffic;

pub(crate) use traffic::{receiver, transponding};

use sim_atmosphere::AtmosphereField;
use sim_geo::UtcTime;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::sensed::{Observed, Weather, WeatherProduct};

use aloft::Sounding;
use report::{Forecasts, Reports};
use scan::Scan;

/// What the stations broadcast, that which matters most first.
const BROADCAST: [WeatherProduct; 6] = [
    WeatherProduct::RegionalRadar,
    WeatherProduct::Metar,
    WeatherProduct::Taf,
    WeatherProduct::NationalRadar,
    WeatherProduct::Aloft,
    WeatherProduct::CloudTops,
];

/// The receiver: what it holds, and the product coming in.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DataLink {
    held: Weather,
    now_utc_s: Option<f64>,
    /// When each product of [`BROADCAST`] was last sent.
    sent_utc_s: [Option<f64>; BROADCAST.len()],
    incoming: Option<Incoming>,
}

/// A product partly received.
#[derive(Debug, Clone, PartialEq)]
enum Incoming {
    Radar(WeatherProduct, Scan),
    CloudTops(Scan),
    Reports(Reports),
    Forecasts(Forecasts),
    Aloft(Sounding),
}

/// The air as the stations find it.
#[derive(Clone, Copy)]
struct Air<'a> {
    field: &'a dyn AtmosphereField,
    utc: UtcTime,
    db: &'a dyn NavDb,
}

impl DataLink {
    /// Receives the next piece of the broadcast at `at`, and gives what the receiver holds
    /// at `utc_s`.
    pub(crate) fn listen(
        &mut self,
        at: LatLon,
        utc_s: f64,
        field: &dyn AtmosphereField,
        db: &dyn NavDb,
    ) -> Weather {
        let since_s = self.now_utc_s.map_or(0.0, |then| utc_s - then);
        if since_s < 0.0 {
            // What was observed later than now is not known now.
            *self = Self::default();
        }
        self.now_utc_s = Some(utc_s);
        self.held.grow_older(since_s.max(0.0) / 60.0);
        let air = Air {
            field,
            utc: UtcTime::from_unix_seconds(utc_s),
            db,
        };
        if self.incoming.is_none() {
            self.incoming = self.next_due(utc_s).map(|due| Incoming::tune(due, at, db));
        }
        if let Some(incoming) = &mut self.incoming
            && incoming.receive(air)
            && let Some(whole) = self.incoming.take()
        {
            whole.keep(&mut self.held);
        }
        self.held.clone()
    }

    /// The next product that is due to be sent.
    fn next_due(&mut self, utc_s: f64) -> Option<WeatherProduct> {
        let every = BROADCAST.into_iter().zip(&mut self.sent_utc_s);
        let mut due = every.filter(|(product, sent)| {
            sent.is_none_or(|sent| utc_s - sent >= product.sent_every_min() * 60.0)
        });
        let (product, sent) = due.next()?;
        *sent = Some(utc_s);
        Some(product)
    }
}

impl Incoming {
    fn tune(product: WeatherProduct, at: LatLon, db: &dyn NavDb) -> Self {
        match product {
            WeatherProduct::NationalRadar => Self::Radar(product, Scan::national_radar(at)),
            WeatherProduct::CloudTops => Self::CloudTops(Scan::cloud_tops(at)),
            WeatherProduct::Metar => Self::Reports(Reports::of(report::stations(at, db))),
            WeatherProduct::Taf => Self::Forecasts(Forecasts::of(report::stations(at, db))),
            WeatherProduct::Aloft => Self::Aloft(Sounding::around(at)),
            _ => Self::Radar(WeatherProduct::RegionalRadar, Scan::regional_radar(at)),
        }
    }

    /// Receives one piece, and says whether it was the last.
    fn receive(&mut self, air: Air<'_>) -> bool {
        match self {
            Self::Radar(_, scan) | Self::CloudTops(scan) => scan.receive(air),
            Self::Reports(reports) => reports.receive(air),
            Self::Forecasts(forecasts) => forecasts.receive(air),
            Self::Aloft(sounding) => sounding.receive(air),
        }
    }

    /// Puts it in the place of what was held of the product.
    fn keep(self, held: &mut Weather) {
        match self {
            Self::Radar(WeatherProduct::NationalRadar, scan) => {
                held.national.receive(scan.picture);
            }
            Self::Radar(_, scan) => held.regional.receive(scan.picture),
            Self::CloudTops(scan) => held.cloud_tops = Some(scan.picture),
            Self::Reports(reports) => held.metars = reports.of,
            Self::Forecasts(forecasts) => held.forecasts = forecasts.of,
            Self::Aloft(sounding) => {
                held.aloft = Observed {
                    of: sounding.of,
                    age_min: 0.0,
                };
            }
        }
    }
}
