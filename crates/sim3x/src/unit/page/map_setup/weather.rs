//! What the map shows of the weather.

use sim3x_avionics::suite::settings::{Shown, WeatherOnMap};

use super::super::super::View;
use super::super::super::forms::Row;
use super::super::map::layer;
use super::shown;

type Part = fn(&mut WeatherOnMap) -> &mut Shown;

/// The products the map shows, by the names of their rows.
const PRODUCTS: [(&str, Part); 9] = [
    ("NEXRAD Radar", |w| &mut w.radar),
    ("Cloud Tops Forecast", |w| &mut w.cloud_tops),
    ("Lightning", |w| &mut w.lightning),
    ("METAR", |w| &mut w.metars),
    ("G-AIRMET", |w| &mut w.airmets),
    ("Center WX Advisory", |w| &mut w.centre_advisories),
    ("SIGMET", |w| &mut w.sigmets),
    ("TFR", |w| &mut w.restrictions),
    ("Pilot Reports", |w| &mut w.pilot_reports),
];

/// The rows of the tab.
pub(super) fn rows(view: &View<'_>) -> Vec<Row> {
    const ANY: [(&str, Shown); 3] = [
        ("Off", Shown::Off),
        ("On", Shown::On),
        ("Auto", Shown::Auto),
    ];
    let setup = view.suite.settings.map;
    let all = layer(setup, "Weather", |l| &mut l.weather);
    let each = PRODUCTS.map(|(name, part)| {
        let mut weather = setup.weather;
        let now = *part(&mut weather);
        shown(setup, name, now, &ANY, |s, v| *part(&mut s.weather) = v)
    });
    std::iter::once(all).chain(each).collect()
}
