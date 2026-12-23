use flightbag_core::SimWptIndex;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{AirportCriteria, NavDb, RunwaySurface, Site, Usage, WantedSurface};

use crate::fixtures::{Waypoint, waypoint_pack};
use crate::{Parts, Sim3xNavDb};

const HERE: LatLon = LatLon::new(38.7, -75.2);
const FUEL: u32 = 1 << 2;
const PRIVATE: u32 = 1 << 6;

/// A public field, a private one, a hospital's heliport and a seaplane base, one after the
/// other to the north.
fn pack(flags: [u32; 4]) -> Vec<u8> {
    let [public, private, heliport, water] = flags;
    waypoint_pack(
        &[
            Waypoint("DE98", 0, "DE", "Field - Lewes", [38.71, -75.2], public, 30),
            Waypoint(
                "DE99",
                0,
                "DE",
                "Ranch - Lewes",
                [38.72, -75.2],
                private,
                34,
            ),
            Waypoint(
                "0DE1",
                10,
                "DE",
                "Hospital - Dover",
                [38.73, -75.2],
                heliport,
                0,
            ),
            Waypoint("0DE2", 11, "DE", "Bay - Lewes", [38.74, -75.2], water, 50),
        ],
        None,
    )
}

fn db(flags: [u32; 4]) -> Sim3xNavDb {
    let bytes = pack(flags);
    assert!(SimWptIndex::from_bytes(&bytes).is_some());
    let parts = Parts {
        waypoints: Some(bytes),
        ..Parts::default()
    };
    Sim3xNavDb::new(parts).expect("the pack is sound")
}

#[test]
fn an_airport_is_public_private_or_not_known() {
    let of = |db: &Sim3xNavDb, ident: &str| {
        let airport = db.airport(ident).expect("a place of the pack");
        (airport.usage, airport.fuel)
    };
    let flagged = db([FUEL, PRIVATE, PRIVATE, 0]);
    assert_eq!(of(&flagged, "DE98"), (Usage::Public, Some(true)));
    assert_eq!(of(&flagged, "DE99"), (Usage::Private, Some(false)));
    // The oldest packs have no flags: nothing is said, rather than something false.
    let plain = db([0; 4]);
    assert_eq!(of(&plain, "DE99"), (Usage::Unknown, None));
}

#[test]
fn a_heliport_is_found_by_name_but_never_offered_as_an_airport() {
    let db = db([FUEL, PRIVATE, 0, 0]);
    assert_eq!(db.named("0DE1", HERE)[0].name, "Hospital");
    assert_eq!(db.airport("0DE1").expect("a heliport").site, Site::Heliport);
    let kind = sim3x_avionics::navdata::PointKind::Airport;
    let offered = db.nearest(kind, HERE, 50);
    assert!(offered.iter().all(|point| !point.ident.starts_with("0DE")));
}

#[test]
fn the_nearest_airports_are_those_the_pilot_wants() {
    let db = db([FUEL, PRIVATE, 0, 0]);
    let near = |criteria: AirportCriteria| -> Vec<String> {
        let found = db.nearest_airports(HERE, &criteria, 15);
        assert_eq!(found.len(), 15);
        let close = |ident: &String| ident.contains("DE");
        let idents = found.into_iter().map(|airport| airport.point.ident);
        idents.filter(close).collect()
    };
    let any = AirportCriteria::default();
    assert_eq!(near(any), ["DE98", "0DE2"]);
    let private = AirportCriteria {
        private: true,
        ..any
    };
    assert_eq!(near(private), ["DE98", "DE99", "0DE2"]);
    let heliports = AirportCriteria {
        heliports: true,
        ..any
    };
    assert_eq!(near(heliports), ["DE98", "0DE1", "0DE2"]);
    let hard = AirportCriteria {
        surface: WantedSurface::HardOnly,
        runway_ft: 4_000.0,
        ..any
    };
    let found = db.nearest_airports(HERE, &hard, 15);
    let long = |airport: &sim3x_avionics::navdata::Airport| {
        let mut runways = airport.runways.iter();
        runways.any(|r| r.surface == RunwaySurface::Hard && r.length_ft >= 4_000.0)
    };
    assert!(found.len() == 15 && found.iter().all(long));
}
