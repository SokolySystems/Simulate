//! The weather of the demonstration: something of every product.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use libm::{cos, exp, pow, sin};

use super::super::FIELD;
use super::super::world::ring;
use crate::earth::LatLon;
use crate::sensed::{
    Advisory, AdvisoryKind, AirmetKind, Aloft, AloftStation, Forecast, Intensity, Metar, Notam,
    Observed, PilotReport, RadarLoop, Reported, SkyCover, Weather, WeatherGrid, WeatherSlice,
};

/// A station's report: identifier, place, ceiling, visibility, wind and the text.
type Report = (
    &'static str,
    [f64; 2],
    Option<f64>,
    Option<f64>,
    [f64; 2],
    &'static str,
);

const REPORTS: [Report; 6] = [
    (
        "KTST",
        [0.0, 0.0],
        Some(4_500.0),
        Some(10.0),
        [120.0, 11.0],
        "KTST 231851Z 12011KT 10SM BKN045 14/08 A3002 RMK AO2 SLP164",
    ),
    (
        "KCOL",
        [20.0, 22.0],
        None,
        Some(10.0),
        [130.0, 9.0],
        "KCOL 231854Z 13009KT 10SM FEW060 15/07 A3001 RMK AO2",
    ),
    (
        "KABL",
        [255.0, 17.0],
        Some(2_100.0),
        Some(4.0),
        [100.0, 14.0],
        "KABL 231855Z AUTO 10014G21KT 4SM BR OVC021 12/10 A2998",
    ),
    (
        "KELM",
        [240.0, 38.0],
        Some(700.0),
        Some(2.0),
        [90.0, 16.0],
        "KELM 231853Z 09016KT 2SM RA BR OVC007 11/10 A2995",
    ),
    (
        "KBRK",
        [285.0, 31.0],
        Some(300.0),
        Some(0.5),
        [0.0, 0.0],
        "KBRK 231856Z AUTO 00000KT 1/2SM FG OVC003 10/10 A2996",
    ),
    (
        "KHAL",
        [262.0, 24.6],
        None,
        None,
        [110.0, 8.0],
        "KHAL 231855Z AUTO 11008KT 13/09 A3000 RMK AO2 PWINO",
    ),
];

/// All of it, as the receiver holds it.
pub(in crate::demo) fn weather() -> Weather {
    Weather {
        metars: metars(),
        forecasts: vec![
            Forecast {
                ident: "KTST".to_owned(),
                text: "KTST 231740Z 2318/2418 12010KT P6SM BKN045 \
                       FM240200 VRB03KT 5SM BR SCT015 \
                       FM241400 15008KT P6SM SCT050"
                    .to_owned(),
                age_min: 74.0,
            },
            Forecast {
                ident: "KELM".to_owned(),
                text: "KELM 231740Z 2318/2418 09015G22KT 3SM -RA OVC009 \
                       TEMPO 2318/2322 1SM RA BR OVC004"
                    .to_owned(),
                age_min: 74.0,
            },
        ],
        notams: notams(),
        advisories: advisories(),
        pilot_reports: pilot_reports(),
        regional: RadarLoop {
            newest: Some(regional(0.0)),
            before: [1.0, 2.0, 3.0, 4.0].map(regional).to_vec(),
        },
        national: RadarLoop {
            newest: Some(national(0.0)),
            before: [1.0, 2.0, 3.0, 4.0].map(national).to_vec(),
        },
        cloud_tops: Some(cloud_tops()),
        turbulence: Observed {
            of: [6_000.0, 10_000.0, 14_000.0, 18_000.0]
                .map(|ft| slice(ft, [285.0, 34.0], &TURBULENCE))
                .to_vec(),
            age_min: 38.0,
        },
        icing: Observed {
            of: [6_000.0, 9_000.0, 12_000.0, 15_000.0]
                .map(|ft| icing(slice(ft, [255.0, 40.0], &ICING)))
                .to_vec(),
            age_min: 38.0,
        },
        lightning: Observed {
            of: strikes(),
            age_min: 4.0,
        },
        aloft: Observed {
            of: aloft(),
            age_min: 185.0,
        },
    }
}

fn metars() -> Vec<Metar> {
    let report = |(ident, [course, nm], ceiling, visibility, [from, kt], text): Report| Metar {
        ident: ident.to_owned(),
        at: FIELD.moved(course, nm),
        text: text.to_owned(),
        ceiling_ft: ceiling,
        visibility_sm: visibility,
        wind_deg: Some(from),
        wind_kt: kt,
        gust_kt: None,
        altimeter_inhg: Some(30.0),
        temperature_c: Some(14.0),
        dewpoint_c: Some(8.0),
        age_min: 12.0,
    };
    REPORTS.map(report).to_vec()
}

fn notams() -> Vec<Notam> {
    let notices = [
        (
            "KTST",
            "!TST 12/014 TST RWY 09/27 CLSD EXC TAX 2312230400-2312231000",
        ),
        (
            "KTST",
            "!TST 12/011 TST NAV ILS RWY 09 GP U/S 2312211200-2312282359",
        ),
        (
            "KABL",
            "!ABL 12/003 ABL AD AP FUEL AVGAS NOT AVBL 2312201300-2312311700",
        ),
    ];
    notices
        .map(|(ident, text)| Notam {
            ident: ident.to_owned(),
            text: text.to_owned(),
            age_min: 95.0,
        })
        .to_vec()
}

fn advisories() -> Vec<Advisory> {
    let area = |kind, text: &str, [course, nm, wide]: [f64; 3], sides, age_min| Advisory {
        kind,
        text: text.to_owned(),
        outline: ring(FIELD.moved(course, nm), wide, sides),
        age_min,
    };
    let airmets = [
        (
            AirmetKind::Turbulence,
            "MOD TURB BLW 080",
            [285.0, 44.0, 22.0],
        ),
        (AirmetKind::Icing, "MOD ICE 060-140", [250.0, 52.0, 26.0]),
        (
            AirmetKind::LowVisibility,
            "CIG BLW 010/VIS BLW 3SM BR",
            [232.0, 40.0, 14.0],
        ),
        (
            AirmetKind::MountainObscuration,
            "MTNS OBSC CLDS/BR",
            [278.0, 34.0, 12.0],
        ),
        (
            AirmetKind::SurfaceWinds,
            "SUSTAINED SFC WNDS GTR THAN 30KT",
            [310.0, 30.0, 13.0],
        ),
        (AirmetKind::WindShear, "LLWS EXP", [205.0, 26.0, 11.0]),
    ];
    let mut all: Vec<Advisory> = airmets
        .map(|(kind, text, place)| {
            let text = alloc::format!("G-AIRMET {}: {text}", kind.name());
            area(AdvisoryKind::Airmet(kind), &text, place, 6, 130.0)
        })
        .to_vec();
    all.extend([
        area(
            AdvisoryKind::Sigmet,
            "SIGMET ROMEO 2 SEV TURB BTN FL180 AND FL240 DUE TO JTST",
            [268.0, 46.0, 24.0],
            7,
            55.0,
        ),
        area(
            AdvisoryKind::CentreAdvisory,
            "CWA 201 LN SCT TSRA MOV FROM 26025KT TOPS TO FL380",
            [262.0, 30.0, 15.0],
            5,
            22.0,
        ),
        area(
            AdvisoryKind::FlightRestriction { active: true },
            "TFR 0/1234 SFC-3000 FT MSL STADIUM. IN EFFECT NOW",
            [225.0, 16.0, 3.0],
            24,
            95.0,
        ),
        area(
            AdvisoryKind::FlightRestriction { active: false },
            "TFR 0/1240 SFC-5000 FT MSL AIR SHOW. IN EFFECT TOMORROW 1500Z-2100Z",
            [292.0, 18.0, 4.0],
            24,
            95.0,
        ),
    ]);
    all
}

/// One report of every kind and severity, in three rows.
fn pilot_reports() -> Vec<PilotReport> {
    let ice = [
        Intensity::Negligible,
        Intensity::Trace,
        Intensity::TraceToLight,
        Intensity::Light,
        Intensity::LightToModerate,
        Intensity::Moderate,
        Intensity::ModerateToSevere,
        Intensity::Severe,
    ];
    let sky = [
        SkyCover::Unknown,
        SkyCover::Clear,
        SkyCover::Few,
        SkyCover::Scattered,
        SkyCover::Broken,
        SkyCover::Overcast,
        SkyCover::InCloud,
    ];
    let bumps = [
        Intensity::Negligible,
        Intensity::Light,
        Intensity::LightToModerate,
        Intensity::Moderate,
        Intensity::ModerateToSevere,
        Intensity::Severe,
        Intensity::Extreme,
    ];
    let rows: [Vec<Reported>; 3] = [
        ice.map(Reported::Icing).to_vec(),
        sky.map(Reported::Sky).to_vec(),
        bumps.map(Reported::Turbulence).to_vec(),
    ];
    let mut reports = Vec::new();
    for (row, of) in (0_u8..).zip(rows) {
        for (column, of) in (0_u8..).zip(of) {
            let from = FIELD.moved(300.0, 44.0);
            let at = from
                .moved(180.0, f64::from(row) * 14.0)
                .moved(90.0, f64::from(column) * 7.0);
            reports.push(PilotReport {
                at,
                of,
                text: reported(of),
                age_min: 35.0,
            });
        }
    }
    reports
}

fn reported(of: Reported) -> String {
    let part = match of {
        Reported::Icing(how) => alloc::format!("/IC {}", how.name()),
        Reported::Sky(cover) => alloc::format!("/SK {cover:?}"),
        Reported::Turbulence(how) => alloc::format!("/TB {}", how.name()),
    };
    alloc::format!("TST UA /OV TSV/TM 1822/FL065/TP C172{part}").to_uppercase()
}

/// How strong a shower at `[column, row]`, `size` cells wide, is at a cell.
fn shower([x, y]: [f64; 2], [cx, cy]: [f64; 2], size: f64) -> f64 {
    exp(-(pow(x - cx, 2.0) + pow(y - cy, 2.0)) / size)
}

fn grid(
    south_west: LatLon,
    [tall, wide]: [f64; 2],
    [columns, rows]: [u16; 2],
    value: impl Fn(f64, f64) -> u8,
) -> WeatherGrid {
    WeatherGrid {
        south_west,
        cell_lon_deg: wide,
        cell_lat_deg: tall,
        columns,
        levels: (0..columns * rows)
            .map(|index| value(f64::from(index % columns), f64::from(index / columns)))
            .collect(),
        age_min: 6.0,
    }
}

/// How far the pictures of the loop are apart, minutes.
const APART_MIN: f64 = 15.0;

/// Showers over the hills, `quarters` of an hour ago, seen by a radar whose reach ends to
/// the east.
fn regional(quarters: f64) -> WeatherGrid {
    let corner = FIELD.moved(268.0, 74.0);
    let mut picture = grid(corner, [0.02, 0.026], [64, 40], |x, y| {
        if pow(x - 28.0, 2.0) + pow(y - 20.0, 2.0) > pow(30.0, 2.0) {
            return WeatherGrid::NOT_COVERED;
        }
        // They move east.
        let x = x + quarters * 2.0;
        let rain =
            8.2 * shower([x, y], [14.0, 22.0], 60.0) + 7.0 * shower([x, y], [24.0, 14.0], 34.0);
        let sum = rain * (1.0 + 0.2 * (sin(x * 1.7) + cos(y * 2.1)));
        if sum > 1.0 {
            (sum as u8).min(WeatherGrid::HEAVIEST)
        } else {
            0
        }
    });
    picture.age_min = 6.0 + quarters * APART_MIN;
    picture
}

/// A front across the country, `quarters` of an hour ago.
fn national(quarters: f64) -> WeatherGrid {
    let corner = LatLon::new(FIELD.lat_deg - 4.0, FIELD.lon_deg - 6.0);
    let mut picture = grid(corner, [0.17, 0.2], [58, 46], |x, y| {
        let x = x + quarters * 0.4;
        let across = x - 22.0 - 0.35 * (y - 23.0);
        let band = 5.5 * exp(-pow(across, 2.0) / 15.0) * (0.75 + 0.25 * sin(y / 2.0));
        let uneven = 0.7 * sin(x * 2.3) * cos(y * 1.9);
        (band + uneven).clamp(0.0, 6.0) as u8
    });
    picture.age_min = 14.0 + quarters * APART_MIN;
    picture
}

/// Higher tops toward the hills, in steps of five hundred feet.
fn cloud_tops() -> WeatherGrid {
    let corner = LatLon::new(FIELD.lat_deg - 1.2, FIELD.lon_deg - 2.2);
    let mut picture = grid(corner, [0.08, 0.1], [40, 30], |x, y| {
        let height = 50.0 * shower([x, y], [13.0, 14.0], 160.0);
        if height < 3.0 { 0 } else { height as u8 }
    });
    picture.age_min = 38.0;
    picture
}

/// The severities of the turbulence, from the edge of its area inward.
const TURBULENCE: [Intensity; 4] = [
    Intensity::Light,
    Intensity::Moderate,
    Intensity::Severe,
    Intensity::Extreme,
];
/// The same of the ice.
const ICING: [Intensity; 4] = [
    Intensity::Trace,
    Intensity::Light,
    Intensity::Moderate,
    Intensity::Severe,
];

/// An area the more severe the higher and the nearer its middle.
fn slice(altitude_ft: f64, [course, nm]: [f64; 2], severities: &[Intensity]) -> WeatherSlice {
    let middle = FIELD.moved(course, nm);
    let corner = LatLon::new(middle.lat_deg - 0.8, middle.lon_deg - 1.04);
    let severity = grid(corner, [0.08, 0.104], [20, 20], |x, y| {
        let part = (0.7 + altitude_ft / 40_000.0) * shower([x, y], [9.5, 9.5], 44.0);
        let steps = severities.len() as f64;
        let index = ((part * (steps + 1.0)) as usize).min(severities.len());
        let found = index.checked_sub(1).and_then(|index| severities.get(index));
        found.map_or(0, |severity| severity.level())
    });
    WeatherSlice {
        altitude_ft,
        severity,
        large_drops: Vec::new(),
    }
}

/// Ice with large drops where it is at least moderate.
fn icing(mut slice: WeatherSlice) -> WeatherSlice {
    let severity = &slice.severity;
    let columns = usize::from(severity.columns);
    let drops = severity.levels.iter().enumerate();
    slice.large_drops = drops
        .filter(|(index, level)| **level >= Intensity::Moderate.level() && index % 2 == 0)
        .map(|(index, _)| {
            let (row, column) = (index / columns, index % columns);
            LatLon::new(
                severity.south_west.lat_deg + (row as f64 + 0.5) * severity.cell_lat_deg,
                severity.south_west.lon_deg + (column as f64 + 0.5) * severity.cell_lon_deg,
            )
        })
        .collect();
    slice
}

/// Strikes about the two showers.
fn strikes() -> Vec<LatLon> {
    let storm = |course: f64, nm: f64, count: u8, wide: f64| {
        let middle = FIELD.moved(course, nm);
        (0..count).map(move |index| {
            let n = f64::from(index);
            middle.moved(n * 137.5, wide * libm::sqrt(n / f64::from(count)))
        })
    };
    storm(276.0, 55.0, 16, 8.0)
        .chain(storm(266.0, 40.0, 9, 5.0))
        .collect()
}

/// A south wind that turns west and grows with height, over places twenty miles apart.
fn aloft() -> Vec<AloftStation> {
    let corner = LatLon::new(FIELD.lat_deg - 1.0, FIELD.lon_deg - 2.4);
    let station = |index: u16| {
        let (row, column) = (f64::from(index / 8), f64::from(index % 8));
        let at = LatLon::new(corner.lat_deg + row * 0.4, corner.lon_deg + column * 0.5);
        let levels = (0..=14_u8)
            .map(|step| {
                let thousands = f64::from(step) * 3.0;
                let near = 1.0 + 0.25 * sin(row * 0.9) * cos(column * 0.7);
                Aloft {
                    altitude_ft: thousands * 1_000.0,
                    from_deg: 170.0 + thousands * 2.4 + 9.0 * sin(column * 0.8 + row * 0.5),
                    speed_kt: (3.0 + thousands * 2.2) * near,
                    temperature_c: 14.0 - 1.98 * thousands + row - 0.4 * column,
                }
            })
            .collect();
        AloftStation { at, levels }
    };
    (0..48).map(station).collect()
}
