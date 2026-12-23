//! The weather of the data link: its page, its symbols on the map, and its windows.

use sim3x_avionics::demo::FIELD;
use sim3x_avionics::suite::settings::Shown;

use super::super::crew::Crew;
use super::{Shot, set_map};
use crate::unit::Key;
use crate::unit::act::{
    HazardAct, HazardWindow, ListId, MapAct, Page, Popup, Setup, Tabs, WeatherChoice,
};

/// The weather page at the product of this place in its column, at this place of the ranges.
fn product(crew: &mut Crew, index: usize, range: usize) {
    crew.unit.state.tabs.insert(Tabs::Weather, index);
    crew.unit.state.map.range = range;
    crew.unit.state.show(Page::Weather);
    if index > 8 {
        // The lower end of the column.
        crew.unit.state.scroll_by(ListId::Page, 1_000.0, 380);
    }
    crew.pass(0.5);
}

fn choose(crew: &mut Crew, choice: WeatherChoice, index: usize) {
    crew.unit.state.tabs.insert(Tabs::Sky(choice), index);
}

/// Looks at the place `nm` away from the field on a course.
fn point(crew: &mut Crew, course_deg: f64, nm: f64) {
    let at = FIELD.moved(course_deg, nm);
    crew.unit.state.map.act(MapAct::Go(at));
    crew.pass(0.5);
}

/// Opens a window once something has been received.
fn window(crew: &mut Crew, window: HazardWindow) {
    crew.pass(0.5);
    crew.open(Popup::Hazard(window));
}

fn legend(crew: &mut Crew, index: usize) {
    product(crew, 0, 16);
    choose(crew, WeatherChoice::Legend, index);
    crew.open(Popup::Hazard(HazardWindow::Legend));
}

pub(super) const SHOTS: &[Shot] = &[
    ("24-weather-radar-combined", |crew| product(crew, 0, 17)),
    ("24-weather-radar-regional", |crew| {
        choose(crew, WeatherChoice::Radar, 2);
        product(crew, 0, 16);
    }),
    ("24-weather-radar-conus", |crew| {
        choose(crew, WeatherChoice::Radar, 1);
        product(crew, 0, 19);
    }),
    ("24-weather-radar-running", |crew| {
        crew.unit.state.hazards.act(HazardAct::Animate);
        product(crew, 0, 16);
    }),
    ("24-weather-cloud-tops", |crew| {
        product(crew, 1, 17);
        point(crew, 270.0, 40.0);
    }),
    ("24-weather-winds-9000ft", |crew| {
        choose(crew, WeatherChoice::Winds, 3);
        product(crew, 2, 16);
    }),
    ("24-weather-winds-lines", |crew| {
        choose(crew, WeatherChoice::Winds, 6);
        product(crew, 2, 18);
    }),
    ("24-weather-temperatures", |crew| {
        choose(crew, WeatherChoice::Temperatures, 3);
        product(crew, 3, 16);
    }),
    ("24-weather-lightning", |crew| product(crew, 4, 16)),
    ("24-weather-metars", |crew| {
        product(crew, 5, 15);
        point(crew, 240.0, 38.0);
    }),
    ("24-weather-airmets", |crew| {
        product(crew, 6, 16);
        point(crew, 285.0, 50.0);
    }),
    ("24-weather-airmets-icing", |crew| {
        choose(crew, WeatherChoice::Airmets, 4);
        product(crew, 6, 16);
    }),
    ("24-weather-centre-advisory", |crew| {
        product(crew, 7, 15);
        point(crew, 262.0, 30.0);
    }),
    ("24-weather-sigmet", |crew| product(crew, 8, 16)),
    ("24-weather-restrictions", |crew| {
        product(crew, 9, 14);
        point(crew, 225.0, 16.0);
    }),
    ("24-weather-pilot-reports", |crew| {
        product(crew, 10, 15);
        let report = crew.flier.weather.as_ref().unwrap().pilot_reports[4].at;
        crew.unit.state.map.act(MapAct::Go(report));
        crew.pass(0.5);
    }),
    ("24-weather-turbulence", |crew| {
        choose(crew, WeatherChoice::Turbulence, 3);
        product(crew, 11, 16);
        point(crew, 285.0, 34.0);
    }),
    ("24-weather-icing", |crew| {
        choose(crew, WeatherChoice::Icing, 1);
        product(crew, 12, 16);
        point(crew, 255.0, 24.0);
    }),
    ("24-weather-none", |crew| {
        crew.flier.fault = |sensed| sensed.weather = None;
        product(crew, 0, 15);
    }),
    ("24-weather-old", |crew| {
        crew.flier.weather.as_mut().unwrap().grow_older(40.0);
        product(crew, 0, 16);
    }),
    ("24-weather-expired", |crew| {
        crew.flier.weather.as_mut().unwrap().grow_older(80.0);
        product(crew, 0, 16);
    }),
    ("24-map-weather", |crew| {
        crew.unit.state.map.range = 15;
        crew.pass(0.5);
    }),
    ("24-map-weather-wide", |crew| {
        set_map(crew, |map| map.weather.airmets = Shown::On);
        crew.unit.state.map.range = 18;
        crew.pass(0.5);
    }),
    ("24-map-told", |crew| {
        crew.unit.state.map.range = 15;
        crew.pass(0.5);
        crew.open(Popup::Hazard(HazardWindow::Told {
            title: "SIGMET".to_owned(),
            text: "SIGMET ROMEO 2 SEV TURB BTN FL180 AND FL240 DUE TO JTST".to_owned(),
        }));
    }),
    ("24-legend-radar", |crew| legend(crew, 0)),
    ("24-legend-cloud-tops", |crew| legend(crew, 1)),
    ("24-legend-wind", |crew| legend(crew, 2)),
    ("24-legend-metar", |crew| legend(crew, 4)),
    ("24-legend-airmet", |crew| legend(crew, 5)),
    ("24-legend-restrictions", |crew| legend(crew, 8)),
    ("24-legend-pilot-reports", |crew| legend(crew, 9)),
    ("24-legend-turbulence", |crew| legend(crew, 10)),
    ("24-legend-icing", |crew| legend(crew, 11)),
    ("40-data-link", |crew| window(crew, HazardWindow::DataLink)),
    ("40-ground-stations", |crew| {
        window(crew, HazardWindow::Stations)
    }),
    ("40-weather-information", |crew| {
        window(crew, HazardWindow::WeatherInfo)
    }),
    ("41-menu-map-more", |crew| {
        window(crew, HazardWindow::MapMore)
    }),
    ("41-menu-map-setup", |crew| {
        crew.unit.state.tabs.insert(Tabs::MapSetup, 5);
        crew.open(Popup::Setup(Setup::Map));
        crew.input(sim_glass::UnitInput::Key(Key::Menu));
        crew.pass(0.5);
    }),
];
