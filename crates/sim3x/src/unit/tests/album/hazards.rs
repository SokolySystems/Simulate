//! Terrain, traffic and the windows that warn of them.

use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::demo::FIELD;
use sim3x_avionics::sensed::{ReceiverState, Sensed, Traffic};
use sim3x_avionics::suite::settings::{AltitudeMode, CautionElevation, HazardSetup};

use super::super::crew::Crew;
use super::{Shot, set_map, settings};
use crate::unit::act::{HazardAct, HazardWindow, MapAct, Page, Popup, Setup, Tabs};

fn page(crew: &mut Crew, page: Page) {
    crew.unit.state.show(page);
    crew.pass(0.5);
}

fn set(crew: &mut Crew, change: impl FnOnce(&mut HazardSetup)) {
    let mut setup = settings(crew).hazards;
    change(&mut setup);
    crew.flier.send(Command::Set(Setting::Hazards(setup)));
    crew.pass(0.5);
}

/// One of every symbol round the aircraft: with and without a track, no threat, near, an
/// alert, on the ground, a vehicle, and an alert past the edge.
fn every_symbol(sensed: &mut Sensed) {
    let fix = sensed.gps.unwrap();
    let own = sensed.air.unwrap().pressure_alt_ft;
    let one =
        |ident: &str, right: f64, nm: f64, above: f64, vs_fpm: f64, track: Option<f64>| Traffic {
            ident: ident.to_owned(),
            at: fix.at.moved(fix.track_deg + right, nm),
            altitude_ft: Some(own + above),
            vs_fpm,
            track_deg: track.map(|deg| fix.track_deg + deg),
            ground_speed_kt: 120.0,
            age_s: 1.0,
            ..Traffic::default()
        };
    let grounded = |traffic: Traffic, vehicle| Traffic {
        on_ground: true,
        ground_speed_kt: 10.0,
        vehicle,
        ..traffic
    };
    sensed.traffic = Some(vec![
        one("OTHER1", 300.0, 4.6, 2_200.0, 0.0, None),
        one("OTHER2", 330.0, 4.9, -1_800.0, 700.0, Some(120.0)),
        one("NEAR1", 30.0, 4.2, 900.0, -800.0, None),
        one("NEAR2", 60.0, 4.4, -500.0, 0.0, Some(250.0)),
        one("ALERT1", 190.0, 0.19, 300.0, 0.0, None),
        one("ALERT2", 5.0, 1.0, -200.0, 0.0, Some(180.0)),
        Traffic {
            ground_speed_kt: 420.0,
            ..one("ALERT3", 357.0, 2.6, 100.0, 0.0, Some(180.0))
        },
        grounded(one("GROUND1", 140.0, 4.0, -2_800.0, 0.0, None), false),
        grounded(one("GROUND2", 165.0, 4.4, -2_800.0, 0.0, Some(90.0)), false),
        grounded(one("OPS 1", 200.0, 4.0, -2_800.0, 0.0, None), true),
        grounded(one("OPS 2", 230.0, 4.4, -2_800.0, 0.0, Some(300.0)), true),
    ]);
}

/// Before a hill that rises to eight hundred feet.
fn hills(crew: &mut Crew, altitude_ft: f64) {
    crew.flier.at = FIELD.moved(270.0, 28.5);
    crew.flier.altitude_ft = altitude_ft;
    crew.pass(3.0);
}

pub(super) const SHOTS: &[Shot] = &[
    ("25-terrain-hills-warning", |crew| {
        crew.unit.state.show(Page::Terrain);
        hills(crew, 700.0);
    }),
    ("25-terrain-hills-caution", |crew| {
        crew.unit.state.show(Page::Terrain);
        crew.unit.state.map.act(MapAct::Zoom(2));
        hills(crew, 880.0);
    }),
    ("25-terrain-500-below", |crew| {
        set(crew, |s| s.terrain.caution = CautionElevation::Below500);
        crew.unit.state.show(Page::Terrain);
        hills(crew, 700.0);
    }),
    ("25-terrain-on-the-ground", |crew| {
        crew.unit.state.show(Page::Terrain);
        hills(crew, 530.0);
        crew.flier.suite.sensed.on_ground = true;
    }),
    ("25-terrain-obstacles", |crew| {
        crew.unit.state.map.act(MapAct::Zoom(2));
        page(crew, Page::Terrain);
    }),
    ("25-terrain-no-profile", |crew| {
        set(crew, |s| {
            s.terrain.profile = false;
            s.terrain.alerts = false;
        });
        page(crew, Page::Terrain);
    }),
    ("25-terrain-sensitivity", |crew| {
        page(crew, Page::Terrain);
        crew.open(Popup::Hazard(HazardWindow::Sensitivity));
    }),
    ("25-map-obstacles-3nm", |crew| {
        crew.unit.state.map.act(MapAct::Zoom(3));
        page(crew, Page::Map);
    }),
    ("26-traffic-every-symbol", |crew| {
        crew.flier.fault = every_symbol;
        set(crew, |s| s.traffic.altitude = AltitudeMode::Unrestricted);
        page(crew, Page::Traffic);
    }),
    ("26-traffic-off-scale", |crew| {
        crew.flier.fault = every_symbol;
        crew.unit.state.hazards.act(HazardAct::ZoomTraffic(1));
        page(crew, Page::Traffic);
    }),
    ("26-traffic-chosen", |crew| {
        crew.flier.fault = every_symbol;
        page(crew, Page::Traffic);
        let near = Some("NEAR2".to_owned());
        crew.unit.state.hazards.act(HazardAct::Choose(near));
    }),
    ("26-traffic-relative-vectors", |crew| {
        set(crew, |s| s.traffic.relative_vectors = true);
        crew.unit.state.hazards.act(HazardAct::ZoomTraffic(-1));
        page(crew, Page::Traffic);
    }),
    ("26-traffic-standby", |crew| {
        crew.flier.fault = |sensed| sensed.data_link.state = ReceiverState::Standby;
        page(crew, Page::Traffic);
    }),
    ("26-traffic-map-3nm-field", |crew| {
        crew.flier.at = FIELD.moved(270.0, 1.0);
        crew.flier.altitude_ft = 900.0;
        crew.unit.state.map.act(MapAct::Zoom(4));
        page(crew, Page::Map);
    }),
    ("26-traffic-map-relative-vectors", |crew| {
        set_map(crew, |map| map.traffic.relative_vectors = true);
        page(crew, Page::Map);
    }),
    ("26-traffic-map-limited", |crew| {
        crew.flier.fault = |sensed| sensed.data_link.uplink = false;
        page(crew, Page::Map);
    }),
    ("29-window-terrain", |crew| hills(crew, 700.0)),
    ("29-window-terrain-full-flight-display", |crew| {
        crew.unit.state.split = false;
        hills(crew, 880.0);
    }),
    ("29-window-traffic", |crew| {
        crew.flier.fault = every_symbol;
        page(crew, Page::Map);
    }),
    ("29-window-traffic-full-flight-display", |crew| {
        crew.flier.fault = every_symbol;
        crew.unit.state.split = false;
        crew.pass(0.5);
    }),
    ("42-setup-map-traffic", |crew| {
        crew.unit.state.tabs.insert(Tabs::MapSetup, 6);
        crew.open(Popup::Setup(Setup::Map));
    }),
    ("42-setup-map-weather", |crew| {
        crew.unit.state.tabs.insert(Tabs::MapSetup, 5);
        crew.open(Popup::Setup(Setup::Map));
    }),
];
