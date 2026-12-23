use flightbag_core::waypoints::{FLAG_APT_HAS_FUEL, FLAG_FIX_CNF};
use flightbag_core::{
    AgencyFreqSite, CommFrequencyRecord, CommFrequencyRole, CommIndex, SimWptIndex,
};
use sim3x_avionics::navdata::PointKind;

use super::{station, supplement};
use crate::fixtures::{Waypoint, waypoint_pack};

fn frequency(role: CommFrequencyRole, freq_khz: u32, sector: &str) -> CommFrequencyRecord {
    CommFrequencyRecord {
        role,
        freq_khz,
        callsign: String::new(),
        sector: sector.to_owned(),
        hours: String::new(),
        remark: String::new(),
    }
}

#[test]
fn a_station_is_split_into_its_name_and_its_frequency() {
    assert_eq!(station("Dupont (114 MHz)"), Some(("Dupont", 114_000)));
    assert_eq!(station("Alturas (116.65 MHz)"), Some(("Alturas", 116_650)));
    assert_eq!(station("Cedar (341 kHz)"), Some(("Cedar", 341)));
    assert_eq!(
        station("St Mary (Old) (112.8 MHz)"),
        Some(("St Mary (Old)", 112_800))
    );
    for described in [
        "Dupont",
        "Dupont (Delaware)",
        "Dupont (x MHz)",
        "Dupont (0 MHz)",
    ] {
        assert_eq!(station(described), None, "{described}");
    }
}

#[test]
fn the_pack_adds_only_what_the_embedded_airports_lack() {
    let wilmington = [39.6787, -75.6066];
    let pack = waypoint_pack(
        &[
            Waypoint(
                "KILG",
                0,
                "DE",
                "New Castle - Wilmington",
                wilmington,
                FLAG_APT_HAS_FUEL,
                73,
            ),
            Waypoint(
                "DE99",
                0,
                "DE",
                "Aero B Ranch - Lewes",
                [38.75, -75.2],
                0,
                34,
            ),
            // The code of an airport elsewhere, which this field is not.
            Waypoint("EGLL", 0, "DE", "Little Heath", [38.6, -75.3], 0, 0),
            Waypoint("DQO", 1, "DE", "Dupont (114 MHz)", [39.678, -75.607], 0, 0),
            Waypoint(
                "PNE",
                8,
                "PA",
                "North Philadelphia (111 MHz)",
                [40.08, -75.01],
                0,
                0,
            ),
            Waypoint("HADIN", 6, "DE", "ZNY Center", [39.575, -75.622], 0, 0),
            Waypoint(
                "KA15S",
                6,
                "DE",
                "ZNY Center",
                [39.5, -75.6],
                FLAG_FIX_CNF,
                0,
            ),
            Waypoint("0DE1", 10, "DE", "A Hospital - Dover", [39.15, -75.5], 0, 0),
        ],
        None,
    );
    let pack = SimWptIndex::from_bytes(&pack).expect("the fixture is a pack");
    let added = supplement(&pack, sim_scenery::builtin_airport_database());
    let of = |ident: &str| added.places.iter().find(|place| place.point.ident == ident);
    assert!(added.fuelled.contains("KILG"));
    assert!(of("KILG").is_none(), "the embedded airport is the one");
    assert!(
        of("0DE1").is_none(),
        "a heliport is no airport for an aeroplane"
    );

    let strip = of("DE99").expect("a strip only the pack has");
    assert_eq!(strip.point.name, "Aero B Ranch");
    assert_eq!(strip.city, "Lewes");
    assert_eq!(strip.point.longest_runway_ft, Some(3_400.0));
    assert!(strip.unlisted);
    assert!(of("EGLL").is_some());

    let vor = of("DQO").expect("a VOR");
    assert_eq!(
        (vor.point.kind, vor.point.khz),
        (PointKind::Vor, Some(114_000))
    );
    let dme = of("PNE").expect("a DME");
    assert_eq!(
        (dme.point.kind, dme.point.khz),
        (PointKind::Fix, Some(111_000))
    );
    let fix = of("HADIN").expect("a fix");
    assert_eq!((fix.point.name.as_str(), fix.unlisted), ("", false));
    assert!(of("KA15S").expect("a computer fix").unlisted);
}

#[test]
fn a_radio_site_has_the_civil_frequency_of_its_low_sector() {
    let comms = CommIndex {
        agency_sites: vec![AgencyFreqSite {
            agency_id: "ZNY".to_owned(),
            agency_name: "LANCASTER".to_owned(),
            lat_deg: 40.1,
            lon_deg: -76.3,
            frequencies: vec![
                frequency(CommFrequencyRole::Center, 285_600, "LOW"),
                frequency(CommFrequencyRole::Center, 133_475, "ULTRA HIGH"),
                frequency(CommFrequencyRole::Center, 126_300, "Low"),
                frequency(CommFrequencyRole::Fss, 122_200, ""),
            ],
        }],
        ..CommIndex::default()
    };
    let one = [Waypoint(
        "DQO",
        1,
        "DE",
        "Dupont (114 MHz)",
        [39.678, -75.607],
        0,
        0,
    )];
    let pack = waypoint_pack(&one, Some(&comms));
    let pack = SimWptIndex::from_bytes(&pack).expect("the fixture is a pack");
    let added = supplement(&pack, sim_scenery::builtin_airport_database());
    let sites: Vec<_> = added.places[1..]
        .iter()
        .map(|place| (place.point.kind, place.point.khz))
        .collect();
    assert_eq!(
        sites,
        [
            (PointKind::Centre, Some(126_300)),
            (PointKind::FlightService, Some(122_200)),
        ]
    );
}
