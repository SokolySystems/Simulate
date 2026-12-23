//! The weather of the data link.

use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::sensed::{DataLink, RadarLoop, Weather};
use sim3x_avionics::suite::settings::{
    AirportFeatures, AirspaceFeatures, DetailLevel, MapLayers, MapOrientation, MapSetup, MapType,
    NavaidFeatures, Shown, TrafficOnMap, WeatherOnMap,
};

use super::super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, HazardAct, HazardWindow, ListId, MapAct, Page, Popup, Setup, Tabs, WeatherChoice,
};

/// Place of each product in the column of the page.
const RADAR: usize = 0;
const CLOUD_TOPS: usize = 1;
const WINDS: usize = 2;
const TEMPERATURES: usize = 3;
const METARS: usize = 5;
const AIRMETS: usize = 6;
const RESTRICTIONS: usize = 9;
const PILOT_REPORTS: usize = 10;
const TURBULENCE: usize = 11;
const ICING: usize = 12;

/// The crew on the weather page at a product.
fn on_page(product: usize) -> Crew {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Weather);
    crew.unit.state.map.range = 15;
    turn_to(&mut crew, product);
    crew
}

/// Touches a product in the column, which scrolls down or up until it is there.
fn turn_to(crew: &mut Crew, product: usize) {
    let button = Act::Tab(Tabs::Weather, product);
    crew.look();
    for px in [0.0, 1_000.0, -1_000.0] {
        // As far as the list lets itself be drawn.
        let limit = crew.unit.hits.iter().find_map(|hit| match hit.action {
            Act::Scroll(ListId::Page, limit) => Some(limit),
            _ => None,
        });
        crew.unit.state.scroll_by(ListId::Page, px, limit.unwrap());
        crew.look();
        // What is scrolled out of the column has no height left.
        let mut hits = crew.unit.hits.iter();
        if hits.any(|hit| hit.action == button && hit.rect.h > 20.0) {
            break;
        }
    }
    crew.tap(&button);
}

/// Changes what is broadcast.
fn broadcast(crew: &mut Crew, change: impl FnOnce(&mut Weather)) {
    change(crew.flier.weather.as_mut().unwrap());
    crew.pass(0.2);
}

/// Touches the map at a place.
fn touch(crew: &mut Crew, at: LatLon) {
    let map = crew.unit.projection.unwrap();
    crew.finger(&[map.project(at.lat_deg, at.lon_deg)]);
}

fn set_map(crew: &mut Crew, change: impl FnOnce(&mut MapSetup)) {
    let mut setup = crew.flier.suite.settings.map;
    change(&mut setup);
    crew.flier.send(Command::Set(Setting::Map(setup)));
    crew.pass(0.2);
}

#[test]
fn every_product_is_on_the_page_with_its_age() {
    let told = [
        "Radar 6 min",
        "Cloud Tops 38 min",
        "Winds 185 min",
        "Temps 185 min",
        "Lightning 4 min",
        "METAR 12 min",
        "G-AIRMET 130 min",
        "CWA 22 min",
        "SIGMET 55 min",
        "TFR 95 min",
        "PIREP 35 min",
        "Turbulence 38 min",
        "Icing 38 min",
    ];
    let mut crew = on_page(RADAR);
    for (product, told) in told.into_iter().enumerate() {
        turn_to(&mut crew, product);
        assert_eq!(crew.unit.state.tab(Tabs::Weather), product);
        assert_eq!(crew.lettered(told), 1, "{told}");
        assert_eq!(crew.lettered("FIS-B"), 1, "the source, with {told}");
    }
}

#[test]
fn what_has_expired_is_gone_and_its_age_is_dashes() {
    let mut crew = on_page(RADAR);
    let with_rain = crew.scene_bytes();
    broadcast(&mut crew, |weather| weather.grow_older(76.0));
    assert_eq!(crew.lettered("Radar ---"), 1);
    let without = crew.scene_bytes();
    broadcast(&mut crew, |weather| weather.regional = RadarLoop::default());
    broadcast(&mut crew, |weather| weather.national = RadarLoop::default());
    assert!(
        without.abs_diff(crew.scene_bytes()) < 200,
        "some rain is left"
    );
    assert!(with_rain > without + 10_000, "there was rain");
    // Reports are good for eight hours.
    turn_to(&mut crew, METARS);
    assert_eq!(crew.lettered("METAR 88 min"), 1);
}

#[test]
fn a_product_that_holds_nothing_does_not_look_as_if_it_did() {
    let mut crew = on_page(AIRMETS);
    broadcast(&mut crew, |weather| {
        weather.advisories.retain(|a| a.text.starts_with("SIGMET"));
    });
    assert_eq!(crew.lettered("G-AIRMET ---"), 1);
    crew.flier.fault = |sensed| sensed.weather = None;
    crew.pass(0.2);
    assert_eq!(crew.lettered("NO WEATHER DATA"), 1);
}

#[test]
fn the_radar_pictures_are_chosen_and_the_age_is_that_of_the_one_seen() {
    let mut crew = on_page(RADAR);
    let choose = |to| Act::Tab(Tabs::Sky(WeatherChoice::Radar), to);
    // Both together have the age of the region's.
    assert_eq!(crew.lettered("Combined"), 1);
    assert_eq!(crew.lettered("Radar 6 min"), 1);
    crew.tap(&choose(1));
    assert_eq!(crew.lettered("CONUS"), 1);
    assert_eq!(crew.lettered("Radar 14 min"), 1);
    crew.tap(&choose(2));
    assert_eq!(crew.lettered("Regional"), 1);
    assert_eq!(crew.lettered("Radar 6 min"), 1);
    assert!(!crew.offers(|act| *act == choose(3)), "there is no fourth");
}

#[test]
fn the_pictures_of_the_last_hour_run_until_they_are_stopped() {
    let mut crew = on_page(RADAR);
    crew.key(Key::Menu);
    crew.tap(&Act::Hazard(HazardAct::Animate));
    crew.key(Key::Back);
    let mut seen = Vec::new();
    for _ in 0..50 {
        crew.pass(0.1);
        for age in [66, 51, 36, 21, 6] {
            if crew.lettered(&format!("Radar {age} min")) == 1 && seen.last() != Some(&age) {
                seen.push(age);
            }
        }
    }
    let loops = [66, 51, 36, 21, 6].repeat(3);
    let started = seen.first().unwrap();
    let from = loops.iter().position(|age| age == started).unwrap();
    assert!(seen.len() >= 5);
    assert_eq!(loops.get(from..from + seen.len()), Some(seen.as_slice()));
    crew.key(Key::Menu);
    crew.tap(&Act::Hazard(HazardAct::Animate));
    crew.key(Key::Back);
    crew.pass(1.0);
    assert_eq!(crew.lettered("Radar 6 min"), 1);
}

#[test]
fn winds_and_temperatures_are_shown_at_the_altitude_chosen() {
    let mut crew = on_page(WINDS);
    assert_eq!(crew.lettered("Surface"), 1);
    let climb = |choice, to| Act::Tab(Tabs::Sky(choice), to);
    let station = crew.flier.weather.as_ref().unwrap().aloft.of[20].clone();
    crew.unit.state.map.act(MapAct::Go(station.at));
    for step in 1..=3 {
        crew.tap(&climb(WeatherChoice::Winds, step));
    }
    assert_eq!(crew.lettered("9000ft"), 1);
    let wind = station.levels[3];
    let told = format!("{:.0}KT", wind.speed_kt);
    assert!(crew.lettered(&told) >= 1, "{told}");
    turn_to(&mut crew, TEMPERATURES);
    crew.tap(&climb(WeatherChoice::Temperatures, 1));
    let told = format!("{:.0}°C", station.levels[1].temperature_c);
    assert!(crew.lettered(&told) >= 1, "{told}");
}

#[test]
fn what_is_touched_is_told_and_its_button_tells_the_rest() {
    let mut crew = on_page(CLOUD_TOPS);
    touch(&mut crew, FIELD.moved(270.0, 30.0));
    assert!(crew.lettered(" kft Top") >= 1);

    turn_to(&mut crew, TURBULENCE);
    touch(&mut crew, FIELD.moved(285.0, 34.0));
    assert!(crew.lettered("Extreme Turbulence") >= 1);

    turn_to(&mut crew, ICING);
    touch(&mut crew, FIELD.moved(255.0, 40.0));
    assert!(crew.lettered(" Icing Potential") >= 1);

    turn_to(&mut crew, RESTRICTIONS);
    touch(&mut crew, FIELD.moved(225.0, 16.0));
    assert_eq!(crew.lettered("Airspace Info"), 1);
    let told = |act: &Act| {
        let Act::Open(Popup::Hazard(HazardWindow::Told { title, text })) = act else {
            return false;
        };
        title == "TFR" && text.contains("STADIUM")
    };
    crew.tap_on(told);
    assert!(matches!(crew.top(), Some(Popup::Hazard(_))));
    crew.key(Key::Back);

    turn_to(&mut crew, PILOT_REPORTS);
    let report = crew.flier.weather.as_ref().unwrap().pilot_reports[3].at;
    touch(&mut crew, report);
    assert_eq!(
        crew.lettered("PIREP"),
        2,
        "beside the age and on the button"
    );
}

#[test]
fn a_flag_leads_to_the_whole_report_the_forecast_and_the_notices() {
    let mut crew = on_page(METARS);
    touch(&mut crew, FIELD.moved(240.0, 38.0));
    assert_eq!(crew.lettered("KELM METAR"), 1);
    crew.tap_on(|act| matches!(act, Act::All(all) if all.contains(&Act::Tab(Tabs::Waypoint, 3))));
    assert_eq!(crew.unit.state.page, Page::Waypoint);
    assert_eq!(crew.lettered("METAR  12 min"), 1);
    assert_eq!(crew.lettered("TAF  74 min"), 1);
    crew.tap(&Act::Tab(Tabs::Waypoint, 5));
    assert_eq!(crew.lettered("No NOTAMs Available"), 1);
}

#[test]
fn an_airports_notices_have_a_tab_of_their_own() {
    let mut crew = Crew::aboard();
    let near = crew.flier.suite.nearest_airport.clone().unwrap();
    assert_eq!(near.ident, "KTST");
    crew.unit.state.looked_up = Some(near);
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    crew.tap(&Act::Tab(Tabs::Waypoint, 5));
    assert_eq!(crew.lettered("NOTAM  95 min"), 1);
    assert_eq!(crew.lettered("!TST"), 2);
}

#[test]
fn one_kind_of_airmet_is_shown_alone() {
    let mut crew = on_page(AIRMETS);
    // Turbulence and mountains in cloud lie over each other here.
    let place = FIELD.moved(280.0, 36.0);
    touch(&mut crew, place);
    assert!(crew.offers(|act| *act == Act::Map(MapAct::TurnFeature(1))));
    for kind in 1..=3 {
        crew.tap(&Act::Tab(Tabs::Sky(WeatherChoice::Airmets), kind));
    }
    assert!(!crew.offers(|act| *act == Act::Map(MapAct::TurnFeature(1))));
    assert_eq!(crew.lettered("MOD TURB"), 1);
}

#[test]
fn the_map_shows_each_product_up_to_the_range_it_is_set_to() {
    let mut crew = Crew::aboard();
    crew.unit.state.map.range = 13;
    assert_eq!(crew.unit.state.map.scale_nm(), 12.0);
    set_map(&mut crew, |map| map.weather.radar = Shown::UpTo(12));
    assert_eq!(crew.lettered("Radar 6 min"), 1);
    assert_eq!(crew.lettered("METAR 12 min"), 1);
    crew.tap(&Act::Map(MapAct::Zoom(-1)));
    assert_eq!(crew.lettered("Radar 6 min"), 0);
    assert_eq!(crew.lettered("METAR 12 min"), 1);
    // Clouds are the other way round.
    set_map(&mut crew, |map| map.weather.cloud_tops = Shown::UpTo(30));
    assert_eq!(crew.lettered("Cloud Tops"), 0);
    crew.tap(&Act::Map(MapAct::Zoom(-1)));
    assert_eq!(crew.lettered("Cloud Tops 38 min"), 1);
    set_map(&mut crew, |map| map.layers.weather = false);
    assert_eq!(crew.lettered("FIS-B"), 0);
}

/// A setup of the map in which every tab of the window has something changed.
fn all_changed() -> MapSetup {
    let made = MapSetup::default();
    MapSetup {
        orientation: MapOrientation::TrackUp,
        north_up_above_nm: Some(50.0),
        north_up_on_ground: !made.north_up_on_ground,
        auto_zoom: !made.auto_zoom,
        detail: DetailLevel::Most,
        compass_arc: !made.compass_arc,
        plan_info: !made.plan_info,
        map_type: MapType::Ifr,
        fuel_range: !made.fuel_range,
        fuel_reserve_min: made.fuel_reserve_min + 5,
        glide_ring: !made.glide_ring,
        altitude_arc: !made.altitude_arc,
        track_log: !made.track_log,
        best_airport_line: !made.best_airport_line,
        field_of_view: !made.field_of_view,
        layers: MapLayers {
            topography: !made.layers.topography,
            terrain: !made.layers.terrain,
            obstacles: !made.layers.obstacles,
            traffic: !made.layers.traffic,
            weather: !made.layers.weather,
            roads: !made.layers.roads,
            cities: !made.layers.cities,
        },
        airports: AirportFeatures {
            large: Shown::Off,
            ..made.airports
        },
        navaids: NavaidFeatures {
            vors: Shown::Off,
            ..made.navaids
        },
        airspaces: AirspaceFeatures {
            class_b: Shown::Off,
            ..made.airspaces
        },
        traffic: TrafficOnMap {
            idents: Shown::Off,
            ..made.traffic
        },
        weather: WeatherOnMap {
            radar: Shown::Off,
            ..made.weather
        },
    }
}

#[test]
fn the_menu_of_a_tab_of_the_setup_puts_back_that_tab_alone() {
    let mut crew = Crew::aboard();
    let restore = |crew: &mut Crew, tab: usize| {
        crew.open(Popup::Setup(Setup::Map));
        crew.tap(&Act::Tab(Tabs::MapSetup, tab));
        crew.key(Key::Menu);
        assert_eq!(crew.lettered("Restore Category Defaults"), 1);
        crew.tap_on(|act| matches!(act, Act::All(all) if all.contains(&Act::Close)));
        assert_eq!(crew.top(), Some(&Popup::Setup(Setup::Map)));
        crew.flier.suite.settings.map
    };
    set_map(&mut crew, |map| *map = all_changed());
    let map = restore(&mut crew, 7);
    let made = MapSetup::default();
    assert_eq!(map.weather, made.weather);
    assert_eq!(map.layers.weather, made.layers.weather);
    assert_eq!(map.traffic, all_changed().traffic);
    let others = (0..7).chain([8]);
    let all = others
        .map(|tab| restore(&mut crew, tab))
        .collect::<Vec<_>>();
    assert_eq!(all.last(), Some(&made));
    assert!(all.windows(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn the_legend_opens_at_the_product_and_turns_to_the_others() {
    let mut crew = on_page(METARS);
    crew.key(Key::Menu);
    let legend = |act: &Act| {
        let window = Act::Instead(Popup::Hazard(HazardWindow::Legend));
        matches!(act, Act::All(all) if all.contains(&window))
    };
    crew.tap_on(legend);
    assert_eq!(crew.lettered("Marginal VFR"), 1);
    crew.tap(&Act::Tab(Tabs::Sky(WeatherChoice::Legend), 5));
    assert_eq!(crew.lettered("Mtn Obscuration"), 1);
    // The map's menu has it among the rest of its rows.
    crew.unit.state.show(Page::Map);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Hazard(HazardWindow::MapMore)));
    crew.tap_on(legend);
    assert_eq!(crew.lettered("No Radar Coverage"), 1);
}

#[test]
fn the_data_link_page_tells_of_the_receiver_its_products_and_its_stations() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Hazard(HazardWindow::DataLink)));
    assert_eq!(crew.lettered("Operating"), 1);
    assert_eq!(crew.lettered("NEXRAD Radar (Regional)"), 1);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Hazard(HazardWindow::Stations)));
    let heard = crew.flier.suite.sensed.data_link.stations.len();
    assert!(heard > 0);
    assert_eq!(crew.lettered(" NM   "), heard);
    crew.flier.fault = |sensed| sensed.data_link.stations.clear();
    crew.pass(0.2);
    assert_eq!(crew.lettered("Not Identified"), 1);
    crew.flier.fault = |sensed| sensed.data_link = DataLink::default();
    crew.pass(0.2);
    assert_eq!(crew.lettered("None Received"), 1);
}

#[test]
fn the_crew_is_told_how_far_to_trust_the_weather_before_it_goes_on() {
    let crew = Crew::at_startup();
    assert_eq!(crew.lettered("CAUTION - ADVISORY ONLY"), 1);
    assert_eq!(crew.lettered("service interruptions"), 1);
    assert!(crew.offers(|act| *act == Act::Continue));
}
