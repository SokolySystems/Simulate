//! What a chart of the country tells beyond names and places.

use super::super::FIELD;
use super::point;
use crate::navdata::{
    AirportMark, AirwayLeg, AirwayLevel, LandingPlace, NavPoint, NavaidKind, NavaidMark, PointKind,
    Surface,
};
use alloc::borrow::ToOwned;
use alloc::vec::Vec;

/// The airports only their owners may use.
const PRIVATE: [&str; 2] = ["KFOR", "KHAL"];

/// Places only a chart shows an aeroplane: identifier, name, what lands there, bearing and
/// distance from the airport.
const OTHERS: [(&str, &str, LandingPlace, [f64; 2]); 3] = [
    (
        "XH1",
        "COUNTY HOSPITAL",
        LandingPlace::Heliport,
        [265.0, 13.0],
    ),
    (
        "XS1",
        "MILL LAKE",
        LandingPlace::SeaplaneBase,
        [300.0, 17.0],
    ),
    ("XU1", "OLD STRIP", LandingPlace::Runways, [240.0, 15.0]),
];

/// Stations that send no radial.
const STATIONS: [(&str, &str, NavaidKind, [f64; 2]); 2] = [
    ("GRA", "GRANTVILLE", NavaidKind::Dme, [102.0, 12.0]),
    ("XMI", "HILLS RANGE", NavaidKind::Tacan, [290.0, 24.0]),
];

/// The legs of the airways: name, the two ends and the lowest altitude to fly them at.
type Leg = (&'static str, [&'static str; 2], Option<f64>);

const LOW: [Leg; 5] = [
    ("V1", ["CHARL", "BRAVO"], Some(3_000.0)),
    ("V1", ["BRAVO", "TSV"], None),
    ("V12", ["ELM", "TSV"], Some(2_500.0)),
    ("V12", ["TSV", "GAMMA"], Some(2_000.0)),
    ("V44", ["COL", "TSV"], Some(2_200.0)),
];

const HIGH: [Leg; 2] = [
    ("J80", ["HOTLY", "TSV"], Some(18_000.0)),
    ("J80", ["TSV", "COL"], Some(18_000.0)),
];

fn placed(ident: &str, name: &str, kind: PointKind, [course, nm]: [f64; 2]) -> NavPoint {
    NavPoint {
        name: name.to_owned(),
        khz: None,
        longest_runway_ft: None,
        at: FIELD.moved(course, nm),
        ..point(ident, kind, course, nm)
    }
}

/// The places a chart shows that are no airports for an aeroplane, or of which nothing is
/// known.
pub(super) fn others() -> impl Iterator<Item = AirportMark> {
    OTHERS
        .into_iter()
        .map(|(ident, name, place, at)| AirportMark {
            point: placed(ident, name, PointKind::Airport, at),
            place,
            surface: Surface::Unknown,
            serviced: false,
            private: false,
            instrument: false,
        })
}

/// Whether only its owner may use the airport `ident`.
pub(super) fn is_private(ident: &str) -> bool {
    PRIVATE.contains(&ident)
}

/// What the navaid at `point` sends.
pub(super) fn navaid(point: NavPoint) -> NavaidMark {
    let kind = match point.ident.as_str() {
        "TSV" => NavaidKind::Vortac,
        "COL" => NavaidKind::VorDme,
        _ => return NavaidMark::of(point),
    };
    NavaidMark { point, kind }
}

/// The stations that send no radial.
pub(super) fn stations() -> impl Iterator<Item = NavaidMark> {
    STATIONS
        .into_iter()
        .map(|(ident, name, kind, at)| NavaidMark {
            point: placed(ident, name, PointKind::Fix, at),
            kind,
        })
}

/// The airways between `points`.
pub(super) fn airways(points: &[NavPoint]) -> Vec<AirwayLeg> {
    let end = |ident: &str| points.iter().find(|point| point.ident == ident).cloned();
    let legs = |level, legs: &[Leg]| -> Vec<AirwayLeg> {
        let known = legs.iter().filter_map(|(route, [from, to], minimum_ft)| {
            Some(AirwayLeg {
                route: (*route).to_owned(),
                level,
                ends: [end(from)?, end(to)?],
                minimum_ft: *minimum_ft,
            })
        });
        known.collect()
    };
    let mut all = legs(AirwayLevel::Low, &LOW);
    all.extend(legs(AirwayLevel::High, &HIGH));
    all
}
