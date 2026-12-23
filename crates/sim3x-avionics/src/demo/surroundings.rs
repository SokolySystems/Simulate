//! The other aircraft, the weather, the satellites and the engine of the demonstration.

use super::FIELD;
use super::world::ring;
use crate::earth::LatLon;
use crate::sensed::{
    Advisory, AdvisoryKind, EngineSensors, Metar, Precipitation, Satellite, Sensed, Traffic,
    Weather,
};
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use libm::{cos, exp, pow, sin};

/// Adds what surrounds the aircraft at `now_s` to what it senses.
pub(super) fn add(mut sensed: Sensed, now_s: f64) -> Sensed {
    sensed.engine = engine(now_s);
    sensed.satellites = satellites();
    if let Some(fix) = sensed.gps {
        sensed.traffic = Some(traffic(fix.at, fix.altitude_ft, now_s));
    }
    sensed.weather = Some(weather());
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

/// A station's report: identifier, place, ceiling, visibility, wind and the text.
type Report = (
    &'static str,
    [f64; 2],
    Option<f64>,
    f64,
    [f64; 2],
    &'static str,
);

const REPORTS: [Report; 5] = [
    (
        "KTST",
        [0.0, 0.0],
        Some(4_500.0),
        10.0,
        [120.0, 11.0],
        "KTST 231851Z 12011KT 10SM BKN045 14/08 A3002 RMK AO2 SLP164",
    ),
    (
        "KCOL",
        [20.0, 22.0],
        None,
        10.0,
        [130.0, 9.0],
        "KCOL 231854Z 13009KT 10SM FEW060 15/07 A3001 RMK AO2",
    ),
    (
        "KABL",
        [255.0, 17.0],
        Some(2_100.0),
        4.0,
        [100.0, 14.0],
        "KABL 231855Z AUTO 10014G21KT 4SM BR OVC021 12/10 A2998",
    ),
    (
        "KELM",
        [240.0, 38.0],
        Some(700.0),
        2.0,
        [90.0, 16.0],
        "KELM 231853Z 09016KT 2SM RA BR OVC007 11/10 A2995",
    ),
    (
        "KBRK",
        [285.0, 31.0],
        Some(300.0),
        0.5,
        [0.0, 0.0],
        "KBRK 231856Z AUTO 00000KT 1/2SM FG OVC003 10/10 A2996",
    ),
];

fn weather() -> Weather {
    let metars = REPORTS
        .iter()
        .map(
            |(ident, [course, nm], ceiling, visibility, [from, kt], text)| Metar {
                ident: (*ident).to_owned(),
                at: FIELD.moved(*course, *nm),
                text: (*text).to_owned(),
                forecast: format!(
                    "{ident} 231740Z 2318/2418 12010KT P6SM BKN045 FM240200 VRB03KT 5SM BR"
                ),
                ceiling_ft: *ceiling,
                visibility_sm: Some(*visibility),
                wind_deg: Some(*from),
                wind_kt: *kt,
                gust_kt: None,
                altimeter_inhg: Some(30.0),
                temperature_c: Some(14.0),
                dewpoint_c: Some(8.0),
                age_min: 12.0,
            },
        )
        .collect();
    let advisory = |kind, text: &str, course, nm, wide, sides| Advisory {
        kind,
        text: text.to_owned(),
        outline: ring(FIELD.moved(course, nm), wide, sides),
    };
    Weather {
        metars,
        advisories: vec![
            advisory(
                AdvisoryKind::Airmet,
                "AIRMET TANGO MOD TURB BLW 080 DUE TO STG LOW LVL WINDS",
                280.0,
                40.0,
                22.0,
                6,
            ),
            advisory(
                AdvisoryKind::FlightRestriction,
                "TFR 0/1234 SFC-3000 FT MSL STADIUM",
                225.0,
                16.0,
                3.0,
                24,
            ),
        ],
        precipitation: Some(rain()),
    }
}

/// Showers over the hills.
fn rain() -> Precipitation {
    let columns = 48_u16;
    let (cell_lat_deg, cell_lon_deg) = (0.02, 0.026);
    let south_west = FIELD.moved(268.0, 74.0);
    let levels = (0..columns * 40)
        .map(|index| {
            let (x, y) = (f64::from(index % columns), f64::from(index / columns));
            let shower = |at: [f64; 2], size: f64| {
                let [cx, cy] = at;
                7.0 * exp(-(pow(x - cx, 2.0) + pow(y - cy, 2.0)) / size)
            };
            let uneven = 0.6 * (sin(x * 1.7) + cos(y * 2.1));
            let sum = shower([14.0, 22.0], 60.0) + shower([24.0, 14.0], 34.0) + uneven;
            if sum > 1.2 { sum.min(6.0) as u8 } else { 0 }
        })
        .collect();
    Precipitation {
        south_west,
        cell_lon_deg,
        cell_lat_deg,
        columns,
        levels,
        age_min: 6.0,
    }
}
