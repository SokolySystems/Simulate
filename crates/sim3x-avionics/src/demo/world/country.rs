//! An invented country round the airport.

use super::super::{FIELD, FIELD_FT, VARIATION_DEG};
use crate::earth::{LatLon, wrap_360};
use crate::navdata::{
    Airport, AirportFrequency, Airspace, AirspaceClass, NavPoint, Obstacle, PointKind, Runway,
    RunwayEnd, RunwayLights, RunwaySurface, Site, Usage, UserSymbol,
};
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use libm::{cos, round, sin};

/// An airport's identifier, name and whether it has a tower; its place; and the course,
/// length and elevation of its runway.
type Field = (&'static str, &'static str, bool, [f64; 2], [f64; 3]);

const FIELDS: [Field; 9] = [
    (
        "KABL",
        "ABLETON MUNI",
        false,
        [255.0, 17.0],
        [60.0, 4_200.0, 180.0],
    ),
    (
        "KBRK",
        "BROOKSIDE",
        false,
        [285.0, 31.0],
        [110.0, 3_100.0, 420.0],
    ),
    (
        "KCOL",
        "COLEMAN REGIONAL",
        true,
        [20.0, 22.0],
        [30.0, 9_500.0, 36.0],
    ),
    (
        "KDUN",
        "DUNMORE",
        false,
        [200.0, 19.0],
        [160.0, 2_700.0, 75.0],
    ),
    (
        "KELM",
        "ELMWOOD FIELD",
        true,
        [240.0, 38.0],
        [80.0, 5_500.0, 260.0],
    ),
    (
        "KFOR",
        "FORDHAM",
        false,
        [330.0, 16.0],
        [140.0, 3_600.0, 310.0],
    ),
    (
        "KGRA",
        "GRANTVILLE",
        false,
        [100.0, 14.0],
        [10.0, 3_900.0, 22.0],
    ),
    (
        "KHAL",
        "HALEY AIR PARK",
        false,
        [262.0, 24.6],
        [50.0, 2_400.0, 205.0],
    ),
    (
        "KIVY",
        "IVYDALE",
        true,
        [150.0, 33.0],
        [120.0, 6_800.0, 14.0],
    ),
];

/// The fields whose runway is grass.
const GRASS: [&str; 2] = ["KDUN", "KHAL"];
/// The fields that sell no fuel.
const DRY: [&str; 3] = ["KBRK", "KFOR", "KHAL"];

/// Other points: identifier, name, kind, bearing and distance from the airport, and the
/// frequency, kilohertz, of a station.
type Place = (&'static str, &'static str, PointKind, [f64; 2], u32);

const PLACES: [Place; 14] = [
    ("COL", "COLEMAN", PointKind::Vor, [20.0, 21.0], 113_400),
    ("ELM", "ELMWOOD", PointKind::Vor, [240.0, 37.0], 116_200),
    ("FD", "FORDHAM", PointKind::Ndb, [331.0, 18.0], 341),
    ("DELTA", "DELTA", PointKind::Fix, [300.0, 12.0], 0),
    ("ESTER", "ESTER", PointKind::Fix, [258.0, 9.0], 0),
    ("FOXEY", "FOXEY", PointKind::Fix, [220.0, 25.0], 0),
    ("GAMMA", "GAMMA", PointKind::Fix, [60.0, 18.0], 0),
    ("HOTLY", "HOTLY", PointKind::Fix, [278.0, 40.0], 0),
    (
        "VPBRG",
        "RIVER BRIDGE",
        PointKind::VisualPoint,
        [235.0, 11.0],
        0,
    ),
    (
        "VPMIL",
        "OLD MILL",
        PointKind::VisualPoint,
        [270.0, 26.0],
        0,
    ),
    ("TSTV", "TESTVILLE", PointKind::City, [350.0, 3.0], 0),
    ("ABLE", "ABLETON", PointKind::City, [252.0, 19.0], 0),
    (
        "ZXX",
        "TEST CENTER",
        PointKind::Centre,
        [0.0, 40.0],
        132_550,
    ),
    (
        "XFS",
        "TEST RADIO",
        PointKind::FlightService,
        [90.0, 25.0],
        122_200,
    ),
];

/// The points besides the airport's own.
pub(super) fn points() -> Vec<NavPoint> {
    let fields = FIELDS.iter().map(
        |(ident, name, towered, [course, nm], [_, length, elevation])| NavPoint {
            ident: (*ident).to_owned(),
            name: (*name).to_owned(),
            region: "XX".to_owned(),
            kind: PointKind::Airport,
            at: FIELD.moved(*course, *nm),
            elevation_ft: Some(*elevation),
            khz: None,
            longest_runway_ft: Some(*length),
            towered: *towered,
            symbol: UserSymbol::Waypoint,
        },
    );
    let places = PLACES
        .iter()
        .map(|(ident, name, kind, [course, nm], khz)| NavPoint {
            ident: (*ident).to_owned(),
            name: (*name).to_owned(),
            region: "XX".to_owned(),
            kind: *kind,
            at: FIELD.moved(*course, *nm),
            elevation_ft: None,
            khz: (*khz > 0).then_some(*khz),
            longest_runway_ft: None,
            towered: false,
            symbol: UserSymbol::Waypoint,
        });
    fields.chain(places).collect()
}

fn runway(point: &NavPoint, [course, length_ft]: [f64; 2], width_ft: f64) -> Runway {
    // Grass is dark, and paved runways of middling length are lit on request.
    let (surface, lights) = if GRASS.contains(&point.ident.as_str()) {
        (RunwaySurface::Turf, RunwayLights::None)
    } else if length_ft < 5_000.0 {
        (RunwaySurface::Hard, RunwayLights::Piloted(122_800))
    } else {
        (RunwaySurface::Hard, RunwayLights::FullTime)
    };
    let half_nm = length_ft / crate::earth::FEET_PER_NM / 2.0;
    let elevation_ft = point.elevation_ft.unwrap_or(FIELD_FT);
    let end = |course: f64| {
        let number = round(wrap_360(course - VARIATION_DEG) / 10.0).max(1.0);
        RunwayEnd {
            ident: format!("{number:02.0}"),
            threshold: point.at.moved(course + 180.0, half_nm),
            course_deg: wrap_360(course),
            elevation_ft,
            glidepath_deg: Some(3.0),
            displaced_ft: 0.0,
        }
    };
    Runway {
        length_ft,
        width_ft,
        surface,
        lights,
        ends: [end(course), end(course + 180.0)],
    }
}

/// The whole of an airport.
pub(super) fn airport(point: NavPoint) -> Airport {
    let known = FIELDS.iter().find(|field| field.0 == point.ident);
    let channel = |service: &str, khz: u32, receive_only: bool| AirportFrequency {
        service: service.to_owned(),
        khz,
        receive_only,
        part_time: false,
        notes: Vec::new(),
    };
    // Each field has channels of its own.
    let step = point.ident.bytes().map(u32::from).sum::<u32>() % 40 * 25;
    let mut frequencies = vec![channel("ATIS", 125_000 + step, true)];
    let runways = match known {
        Some((_, _, towered, _, [course, length, _])) => {
            if *towered {
                let mut tower = channel("Tower", 118_000 + step, false);
                tower.part_time = true;
                tower.notes = vec!["Hours 0600-2200".to_owned()];
                frequencies.push(tower);
                frequencies.push(channel("Ground", 121_700, false));
            } else {
                frequencies.push(channel("CTAF", 122_800 + step % 300, false));
            }
            vec![runway(&point, [*course, *length], 75.0)]
        }
        None => {
            frequencies.push(channel("CTAF", 123_000, false));
            let mut main = runway(&point, [90.0, 6_076.0], 100.0);
            let [east, west] = &mut main.ends;
            "09".clone_into(&mut east.ident);
            "27".clone_into(&mut west.ident);
            vec![main]
        }
    };
    Airport {
        city: format!("{} TOWN", point.ident.trim_start_matches('K')),
        usage: if super::charted::is_private(&point.ident) {
            Usage::Private
        } else {
            Usage::Public
        },
        site: Site::Land,
        fuel: Some(!DRY.contains(&point.ident.as_str())),
        runways,
        frequencies,
        point,
    }
}

/// A ring of `sides` places `nm` from `centre`.
pub(crate) fn ring(centre: LatLon, nm: f64, sides: u8) -> Vec<LatLon> {
    (0..sides)
        .map(|side| centre.moved(360.0 * f64::from(side) / f64::from(sides), nm))
        .collect()
}

/// Who controls the airspace `name`.
fn agency(name: &str) -> Option<&'static str> {
    let agencies = [
        ("COLEMAN", "COLEMAN APPROACH"),
        ("ELMWOOD", "ELMWOOD TOWER"),
        ("IVYDALE", "IVYDALE TOWER"),
        ("HILLS", "TEST CENTER"),
    ];
    let known = agencies.iter().find(|(start, _)| name.starts_with(start));
    known.map(|(_, agency)| *agency)
}

/// The frequencies of an agency that controls airspace.
pub(super) fn controllers(agency: &str) -> Vec<AirportFrequency> {
    let channel = |service: &str, khz: u32, notes: &[&str]| AirportFrequency {
        service: format!("{agency} {service}"),
        khz,
        receive_only: false,
        part_time: false,
        notes: notes.iter().map(|&note| note.to_owned()).collect(),
    };
    vec![
        channel("Low", 124_350, &["Sector: LOW"]),
        channel("High", 133_475, &[]),
    ]
}

/// An airspace: its name and class, its floor and ceiling, the bearing and distance of its
/// middle, and the distance and number of its corners.
type Space = (&'static str, AirspaceClass, [f64; 2], [f64; 2], (f64, u8));

/// The airspaces round the towered airports, and one of every other kind.
#[rustfmt::skip]
const SPACES: [Space; 12] = [
    ("COLEMAN CLASS C", AirspaceClass::C, [0.0, 4_100.0], [20.0, 22.0], (5.0, 36)),
    ("COLEMAN CLASS C", AirspaceClass::C, [1_300.0, 4_100.0], [20.0, 22.0], (10.0, 36)),
    ("ELMWOOD CLASS D", AirspaceClass::D, [0.0, 2_800.0], [240.0, 38.0], (4.2, 30)),
    ("IVYDALE CLASS D", AirspaceClass::D, [0.0, 2_500.0], [150.0, 33.0], (4.3, 30)),
    ("R-9901", AirspaceClass::Restricted, [0.0, 18_000.0], [275.0, 13.0], (2.6, 6)),
    ("HILLS MOA", AirspaceClass::Military, [8_000.0, 18_000.0], [300.0, 44.0], (12.0, 5)),
    ("FARLEY CLASS B", AirspaceClass::B, [0.0, 10_000.0], [0.0, 60.0], (7.0, 40)),
    ("FARLEY CLASS B", AirspaceClass::B, [3_000.0, 10_000.0], [0.0, 60.0], (15.0, 60)),
    ("P-9902", AirspaceClass::Prohibited, [0.0, 5_000.0], [320.0, 27.0], (2.0, 24)),
    ("W-9903", AirspaceClass::Warning, [0.0, 24_000.0], [105.0, 48.0], (14.0, 4)),
    ("A-9904", AirspaceClass::Alert, [0.0, 4_500.0], [205.0, 38.0], (7.0, 7)),
    ("CAPITAL ZONE", AirspaceClass::Other, [0.0, 3_000.0], [60.0, 40.0], (5.0, 8)),
];

/// The airspaces of the country.
pub(super) fn airspaces() -> Vec<Airspace> {
    let space = |(name, class, limits, place, shape): &Space| {
        let ([floor_ft, ceiling_ft], [course, nm], (reach_nm, sides)) = (*limits, *place, *shape);
        Airspace {
            name: (*name).to_owned(),
            class: *class,
            floor_ft,
            ceiling_ft,
            outline: ring(FIELD.moved(course, nm), reach_nm, sides),
            agency: agency(name).map(str::to_owned),
        }
    };
    SPACES.iter().map(space).collect()
}

/// The masts of the country.
pub(super) fn obstacles() -> Vec<Obstacle> {
    let masts = [
        [258.0, 22.0, 1_180.0],
        [266.0, 20.5, 620.0],
        [250.0, 13.0, 480.0],
        [272.0, 23.0, 1_650.0],
        [30.0, 6.0, 390.0],
        [262.0, 21.5, 560.0],
    ];
    masts
        .map(|[course, nm, height_ft]| {
            let at = FIELD.moved(course, nm);
            Obstacle {
                at,
                top_msl_ft: ground_ft(at) + height_ft,
                height_ft,
                lighted: height_ft > 500.0,
            }
        })
        .to_vec()
}

/// Height of the ground, feet: a plain that rolls gently and rises to hills in the west.
pub(super) fn ground_ft(at: LatLon) -> f64 {
    let north = (at.lat_deg - FIELD.lat_deg) * 60.0;
    let west = (FIELD.lon_deg - at.lon_deg) * 46.6;
    let rolls = sin(north * 0.9) * cos(west * 0.7) + sin(north * 0.31 + west * 0.23);
    let rise = ((west - 8.0) / 14.0).clamp(0.0, 1.0);
    let ridges = sin(west * 0.55 + north * 0.35).max(0.0) * cos(north * 0.21 + 1.0).abs();
    let far = (((west - 24.0) / 10.0).clamp(0.0, 1.0)) * 1_300.0;
    (FIELD_FT + 18.0 * rolls + rise * (180.0 + 1_150.0 * ridges) + far * (0.5 + ridges)).max(0.0)
}
