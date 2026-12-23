//! What the map shows of the weather.

use sim3x_avionics::suite::settings::{MapSetup, Shown};

use super::super::super::View;
use super::super::super::forms::Row;
use super::super::map::layer;
use super::ranges;

type Part = fn(&mut MapSetup) -> &mut Shown;

/// The products the map shows, by the names of their rows.
const PRODUCTS: [(&str, Part); 9] = [
    ("NEXRAD Radar", |s| &mut s.weather.radar),
    ("Cloud Tops Forecast", |s| &mut s.weather.cloud_tops),
    ("Lightning", |s| &mut s.weather.lightning),
    ("METAR", |s| &mut s.weather.metars),
    ("G-AIRMET", |s| &mut s.weather.airmets),
    ("Center WX Advisory", |s| &mut s.weather.centre_advisories),
    ("SIGMET", |s| &mut s.weather.sigmets),
    ("TFR", |s| &mut s.weather.restrictions),
    ("Pilot Reports", |s| &mut s.weather.pilot_reports),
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
    let each = PRODUCTS.map(|(name, part)| ranges(setup, name, &ANY, part));
    std::iter::once(all).chain(each).collect()
}
