//! The other aircraft, the weather, the satellites and the engine of the demonstration.

mod weather;

use super::FIELD;
use crate::earth::LatLon;
use crate::sensed::{EngineSensors, GroundStation, Satellite, Sensed, Traffic, Weather};
use alloc::borrow::ToOwned;
use alloc::vec::Vec;
use libm::sin;

pub(super) use weather::weather;

/// Adds what surrounds the aircraft at `now_s` to what it senses.
pub(super) fn add(mut sensed: Sensed, weather: &Weather, now_s: f64) -> Sensed {
    sensed.engine = engine(now_s);
    sensed.satellites = satellites();
    if let Some(fix) = sensed.gps {
        let mut heard = traffic(fix.at, fix.altitude_ft, now_s);
        heard.extend(on_the_field(now_s));
        sensed.traffic = Some(heard);
    }
    sensed.data_link.uplink = true;
    sensed.data_link.stations = stations();
    sensed.weather = Some(weather.clone());
    sensed
}

/// A cruise at three quarters power, its gauges a little alive.
fn engine(now_s: f64) -> EngineSensors {
    let sway = |period: f64, size: f64| sin(now_s / period) * size;
    let burnt = now_s / 3_600.0 * 4.6;
    EngineSensors {
        rpm: Some(2_480.0 + sway(7.0, 6.0)),
        manifold_inhg: Some(23.8 + sway(11.0, 0.05)),
        fuel_flow_gph: Some(9.6 + sway(5.0, 0.1)),
        fuel_psi: Some(24.0 + sway(3.0, 0.3)),
        oil_psi: Some(71.0 + sway(9.0, 0.6)),
        oil_f: Some(188.0 + sway(60.0, 1.5)),
        cht_f: [346.0, 361.0, 355.0, 339.0].map(|f| Some(f + sway(40.0, 2.0))),
        egt_f: [1_372.0, 1_401.0, 1_388.0, 1_356.0].map(|f| Some(f + sway(13.0, 4.0))),
        fuel_left_gal: Some(23.5 - burnt),
        fuel_right_gal: Some(21.0 - burnt),
        volts: Some(28.1),
        amps: Some(6.0),
        flaps_deg: Some(0.0),
        pitch_trim: Some(0.08),
    }
}

fn satellites() -> Vec<Satellite> {
    let sky: [[f32; 4]; 12] = [
        [2.0, 61.0, 40.0, 0.86],
        [5.0, 34.0, 112.0, 0.71],
        [7.0, 18.0, 301.0, 0.48],
        [9.0, 72.0, 205.0, 0.93],
        [13.0, 27.0, 251.0, 0.64],
        [15.0, 9.0, 158.0, 0.22],
        [18.0, 45.0, 331.0, 0.78],
        [21.0, 52.0, 88.0, 0.82],
        [26.0, 22.0, 18.0, 0.55],
        [29.0, 38.0, 176.0, 0.7],
        [46.0, 33.0, 232.0, 0.74],
        [48.0, 30.0, 146.0, 0.69],
    ];
    sky.map(|[prn, elevation_deg, azimuth_deg, signal]| Satellite {
        prn: prn as u8,
        elevation_deg,
        azimuth_deg,
        signal,
        used: signal > 0.3,
    })
    .to_vec()
}

/// Aircraft that keep the demonstration company: each circles a place near it.
fn traffic(here: LatLon, altitude_ft: f64, now_s: f64) -> Vec<Traffic> {
    let others = [
        ("N731TA", 20.0, 3.4, 800.0, 400.0, 96.0),
        ("N88KW", 75.0, 5.2, -700.0, 0.0, 110.0),
        ("SKW4471", 330.0, 9.0, 6_200.0, -1_100.0, 285.0),
        ("N502RP", 140.0, 7.5, 1_600.0, 650.0, 124.0),
        ("N12GL", 95.0, 11.0, -1_900.0, 0.0, 88.0),
    ];
    others
        .map(|(ident, course, nm, above, vs_fpm, speed)| {
            let turned = course + now_s / 9.0;
            Traffic {
                ident: ident.to_owned(),
                at: here.moved(turned, nm),
                altitude_ft: Some(altitude_ft + above),
                vs_fpm,
                track_deg: Some((turned + 90.0) % 360.0),
                ground_speed_kt: speed,
                age_s: 0.4,
                ..Traffic::default()
            }
        })
        .to_vec()
}

/// What rolls and what stands on the airport.
fn on_the_field(now_s: f64) -> Vec<Traffic> {
    let along = 0.25 * sin(now_s / 30.0);
    let parked = [
        ("N44TX", FIELD.moved(90.0, along), Some(90.0), 14.0, false),
        ("N9021B", FIELD.moved(200.0, 0.3), None, 0.0, false),
        ("OPS 4", FIELD.moved(150.0, 0.25), Some(240.0), 9.0, true),
        ("OPS 7", FIELD.moved(330.0, 0.3), None, 0.0, true),
    ];
    parked
        .map(|(ident, at, track_deg, speed, vehicle)| Traffic {
            ident: ident.to_owned(),
            at,
            altitude_ft: Some(super::FIELD_FT),
            track_deg,
            ground_speed_kt: speed,
            on_ground: true,
            vehicle,
            age_s: 1.0,
            ..Traffic::default()
        })
        .to_vec()
}

/// The ground stations in reach, the nearest the loudest.
fn stations() -> Vec<GroundStation> {
    [(40.0, 12.0, 0.92), (170.0, 38.0, 0.61), (300.0, 71.0, 0.27)]
        .map(|(course, nm, signal)| GroundStation {
            at: FIELD.moved(course, nm),
            signal,
        })
        .to_vec()
}
