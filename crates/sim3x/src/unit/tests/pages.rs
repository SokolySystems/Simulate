//! What the pages show and let the crew do.

use super::crew::Crew;
use crate::unit::act::{Act, MapAct, Nearest, Page, PointFor, Popup, Tabs};
use crate::unit::state::{main_pages, nearest_pages};
use sim3x_avionics::command::{Command, RadioCommand, Setting, TunerId};
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::engine::EngineCommand;

/// Whether every region that is on top can be touched somewhere.
fn all_within_reach(crew: &Crew) -> Result<(), Act> {
    for hit in crew.unit.focusable() {
        let same = |act: &Act| *act == hit.action;
        if !crew.offers(same) {
            return Err(hit.action.clone());
        }
    }
    Ok(())
}

#[test]
fn every_page_is_drawn_and_all_it_offers_can_be_touched() {
    let mut crew = Crew::aboard();
    crew.flier.suite.settings.display.checklist_page = true;
    let mut pages = main_pages(&crew.flier.suite);
    pages.extend(nearest_pages(&crew.flier.suite));
    assert_eq!(pages.len(), 21);
    for page in pages {
        crew.unit.state.show(page);
        crew.look();
        assert_eq!(all_within_reach(&crew), Ok(()), "{page:?}");
        for tabs in [
            Tabs::Waypoint,
            Tabs::Weather,
            Tabs::Info,
            Tabs::Engine,
            Tabs::Chart,
        ] {
            for index in 1..6 {
                if crew.offers(|act| *act == Act::Tab(tabs, index)) {
                    crew.tap(&Act::Tab(tabs, index));
                    assert_eq!(all_within_reach(&crew), Ok(()), "{page:?} {index}");
                }
            }
        }
    }
}

#[test]
fn every_page_has_a_name_that_leads_to_it() {
    let mut crew = Crew::aboard();
    let pages = main_pages(&crew.flier.suite);
    for page in pages {
        crew.tap(&Act::Open(Popup::SelectPage));
        crew.tap(&Act::Show(page));
        assert_eq!(crew.unit.state.page, page);
    }
}

#[test]
fn a_nearest_airport_leads_to_its_page_and_its_channels_to_a_radio() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Nearest(Nearest::Airport));
    crew.look();
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Choices(_))));
    crew.tap_on(|act| {
        matches!(
            act,
            Act::SendClose(Command::Radio(RadioCommand::Standby(TunerId::Com(0), _)))
        )
    });
    let standby = crew.flier.suite.radios.com[0].standby_khz;
    let tuned = crew.unit.cache.airports.iter();
    let mut channels = tuned.flat_map(|airport| &airport.frequencies);
    assert!(channels.any(|channel| channel.khz == standby));
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Look, _)));
    assert_eq!(crew.unit.state.page, Page::Waypoint);
    assert!(crew.unit.state.looked_up.is_some());
}

#[test]
fn the_engine_strip_opens_its_page_and_the_fuel_is_set_there() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Show(Page::Engine));
    crew.tap_on(|act| {
        let lean = Command::Engine(EngineCommand::LeanAssist(true));
        *act == Act::Send(lean)
    });
    assert!(crew.flier.suite.engine.lean.is_some());
    crew.tap(&Act::Tab(Tabs::Engine, 1));
    crew.tap(&Act::Send(Command::Engine(EngineCommand::FuelTabs)));
    let tabs = crew.flier.suite.aircraft.fuel_tabs_gal;
    assert!((crew.flier.suite.engine.fuel_remaining_gal - tabs).abs() < 0.1);
}

#[test]
fn the_page_menu_changes_the_map() {
    let mut crew = Crew::aboard();
    let traffic = crew.flier.suite.settings.map.layers.traffic;
    crew.key(crate::unit::Key::Menu);
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Map(map))) if map.layers.traffic != traffic)
    });
    assert_ne!(crew.flier.suite.settings.map.layers.traffic, traffic);
}

#[test]
fn the_waypoint_page_starts_with_an_airport_and_has_it_whole() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    let shown = crew.unit.state.subject(&crew.flier.suite).unwrap();
    assert_eq!(shown.ident, "KTST");
    assert!(crew.unit.cache.detail("KTST").is_some());
    crew.tap(&Act::Tab(Tabs::Waypoint, 2));
    assert!(!crew.offers(|act| *act == Act::Map(MapAct::Look)));
}

#[test]
fn an_alert_brings_up_a_window_until_it_is_touched() {
    let mut crew = Crew::aboard();
    // Just over the hills, and they rise ahead.
    let hills = sim3x_avionics::demo::FIELD.moved(270.0, 30.0);
    crew.flier.at = hills;
    crew.flier.altitude_ft = crew.flier.world.terrain_ft(hills).unwrap() + 80.0;
    crew.pass(5.0);
    assert!(crew.flier.suite.hazards.terrain.is_some());
    crew.tap(&Act::Hush);
    assert!(!crew.offers(|act| *act == Act::Hush));
}
