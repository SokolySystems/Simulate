use flightbag_core::waypoints::{FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_FUEL, FLAG_APT_PRIVATE};
use flightbag_core::{CommFrequencyRecord, CommFrequencyRole, CommIndex};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    AirportCriteria, AirportMark, AirwayLevel, ApproachGuidance, Database, FixRole, NavDb,
    NavaidKind, PointKind, Site, Surface, Usage,
};

use super::Sim3xNavDb;
use crate::error::NavDataError;
use crate::fixtures::{Shelf, Waypoint, airspace_archive, delaware_pack, waypoint_pack};
use crate::parts::Parts;

const WILMINGTON: LatLon = LatLon::new(39.6787, -75.6066);

/// The corners of a box around it.
const AROUND_WILMINGTON: [LatLon; 2] = [LatLon::new(38.0, -77.0), LatLon::new(41.0, -74.0)];

const OBSTACLE: &str = "  CURRENCY DATE = 11/26/26\n\
10-000123 O US DE WILMINGTON       39 42 30.00N 075 36 15.50W TOWER              1 00310 00505 R 4 D M \
1998AEA00512OE A 2026123\n";

fn waypoints() -> Vec<u8> {
    let frequency = CommFrequencyRecord {
        role: CommFrequencyRole::Tower,
        freq_khz: 125_950,
        callsign: "WILMINGTON TOWER".to_owned(),
        sector: String::new(),
        hours: String::new(),
        remark: String::new(),
    };
    let comms = CommIndex {
        by_airport: [("KILG".to_owned(), vec![frequency])].into(),
        ..CommIndex::default()
    };
    let here = [WILMINGTON.lat_deg, WILMINGTON.lon_deg];
    waypoint_pack(
        &[
            Waypoint(
                "KILG",
                0,
                "DE",
                "New Castle - Wilmington",
                here,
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
            Waypoint("HADIN", 6, "DE", "ZNY Center", [39.575, -75.622], 0, 0),
            Waypoint("HADIN", 6, "MT", "ZLC Center", [46.0, -110.0], 0, 0),
            Waypoint(
                "VCN",
                1,
                "NJ",
                "Cedar Lake (115.2 MHz)",
                [39.537_672, -74.967_144],
                0,
                0,
            ),
        ],
        Some(&comms),
    )
}

fn parts() -> Parts {
    let class_d = Shelf {
        corners: [39.6, -75.7, 39.8, -75.5],
        words: vec![
            ("airspace_key", "ILG"),
            ("name", "WILMINGTON"),
            ("class", "D"),
            ("local_type", "CLASS_D"),
            ("part", "full"),
            ("lower_datum", "sfc"),
            ("upper_datum", "msl"),
        ],
        numbers: vec![("lower_ft", 0), ("upper_ft", 2_600)],
    };
    Parts {
        waypoints: Some(waypoints()),
        waypoint_cycle: Some("2611".to_owned()),
        procedures: Some(delaware_pack()),
        airspace: Some(airspace_archive(&[class_d])),
        obstacles: Some(OBSTACLE.as_bytes().to_vec()),
        ..Parts::default()
    }
}

fn near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

#[test]
fn a_database_that_is_not_installed_is_missing() {
    use Database::{Navigation, Obstacle, Terrain};
    assert_eq!(
        Sim3xNavDb::default().missing(),
        [Navigation, Terrain, Obstacle]
    );
    let db = Sim3xNavDb::new(parts()).unwrap();
    assert_eq!(db.missing(), [Terrain]);
}

#[test]
fn a_database_is_shared_between_threads() {
    fn shared<T: Send + Sync + NavDb + 'static>(_: &T) {}
    shared(&Sim3xNavDb::default());
}

#[test]
fn airports_need_no_files() {
    let db = Sim3xNavDb::open(&["/no/such/directory".into()]);
    let airport = db.airport(" kilg ").expect("Wilmington is embedded");
    assert_eq!(
        (airport.point.ident.as_str(), airport.city.as_str()),
        ("KILG", "Wilmington")
    );
    assert!(airport.point.towered);
    assert!(
        airport
            .point
            .longest_runway_ft
            .is_some_and(|ft| near(ft, 7_275.0, 1.0))
    );
    assert_eq!(airport.runways.len(), 3);
    assert!(
        airport
            .frequencies
            .iter()
            .any(|f| f.service == "Tower" && f.khz == 126_000)
    );

    let ends = || airport.runways.iter().flat_map(|runway| &runway.ends);
    let end = ends().find(|end| end.ident == "09").expect("runway 09");
    let other = ends().find(|end| end.ident == "27").expect("runway 27");
    assert!(near(
        end.course_deg,
        end.threshold.course_deg(other.threshold),
        0.2
    ));
    assert!(near(end.elevation_ft, 80.0, 2.0));

    assert_eq!(
        db.nearest(PointKind::Airport, WILMINGTON, 1)[0].ident,
        "KILG"
    );
    assert_eq!(
        db.searching("wilmington", true, WILMINGTON, 1)[0].ident,
        "KILG"
    );
    assert!(
        near(db.variation_deg(WILMINGTON), -11.5, 0.5),
        "west is negative"
    );
    let coverage: Vec<_> = db.editions().into_iter().map(|e| e.coverage).collect();
    assert_eq!(coverage, ["Airports and Runways"]);
}

#[test]
fn a_part_that_is_missing_has_no_answers() {
    let db = Sim3xNavDb::default();
    assert!(db.airport("KXXX").is_none());
    assert!(db.nearest(PointKind::Vor, WILMINGTON, 5).is_empty());
    assert!(db.procedures("KILG").is_empty());
    assert!(db.procedure("KILG", "I01", None).is_empty());
    assert!(db.airway("V16", "ENO", "VCN").is_empty());
    assert!(db.airway_through("V16", "ENO").is_empty());
    for level in [AirwayLevel::Low, AirwayLevel::High] {
        assert!(db.airway_legs(WILMINGTON, 99.0, level, 9).is_empty());
    }
    assert!(db.navaid_marks(AROUND_WILMINGTON, 9).is_empty());
    assert!(db.airspaces(WILMINGTON, 99.0).is_empty());
    assert!(db.obstacles(WILMINGTON, 99.0).is_empty());
    assert_eq!(db.terrain_ft(WILMINGTON), None);
}

/// A database with one of each kind of airport and of navaid.
fn one_of_each() -> Sim3xNavDb {
    let paved = FLAG_APT_PRIVATE | FLAG_APT_HARD_SURFACE;
    let pack = waypoint_pack(
        &[
            Waypoint("DE98", 0, "DE", "Hangar - Dover", [39.1, -75.6], paved, 25),
            Waypoint("DE99", 0, "DE", "Ranch - Lewes", [38.75, -75.2], 0, 34),
            Waypoint("DE97", 0, "DE", "Meadow - Lewes", [38.8, -75.2], 0, 0),
            Waypoint("0DE1", 10, "DE", "A Hospital - Dover", [39.15, -75.5], 0, 0),
            Waypoint("0DE2", 11, "DE", "A Cove - Dover", [39.2, -75.5], 0, 0),
            Waypoint(
                "VCN",
                1,
                "NJ",
                "Cedar Lake (115.2 MHz)",
                [39.54, -74.97],
                0,
                0,
            ),
            Waypoint(
                "PNE",
                8,
                "PA",
                "Philadelphia (111 MHz)",
                [40.08, -75.01],
                0,
                0,
            ),
            Waypoint("GX", 5, "PA", "Beacon (341 kHz)", [40.0, -75.1], 0, 0),
        ],
        None,
    );
    Sim3xNavDb::new(Parts {
        waypoints: Some(pack),
        procedures: Some(delaware_pack()),
        ..Parts::default()
    })
    .expect("the parts are sound")
}

#[test]
fn a_chart_marks_what_the_pack_knows_of_airports_and_navaids() {
    let db = one_of_each();
    let marks = db.airport_marks(AROUND_WILMINGTON, 500);
    let of = |ident: &str| -> &AirportMark {
        let found = marks.iter().find(|mark| mark.point.ident == ident);
        found.unwrap_or_else(|| panic!("no {ident}"))
    };
    let kilg = of("KILG");
    assert_eq!((kilg.surface, kilg.instrument), (Surface::Hard, true));
    assert_eq!(
        (of("DE98").surface, of("DE98").usage),
        (Surface::Hard, Usage::Private)
    );
    assert_eq!(
        (of("DE99").surface, of("DE99").usage),
        (Surface::Soft, Usage::Public)
    );
    assert_eq!(of("DE97").surface, Surface::Unknown);
    assert_eq!(of("0DE1").site, Site::Heliport);
    assert_eq!(of("0DE2").site, Site::Water);
    assert_eq!(of("0DE2").point.name, "A Cove");
    // It is found by its name, and offered as the nearest only to those who want heliports.
    assert_eq!(db.named("0DE1", WILMINGTON).len(), 1);
    let offered = |heliports: bool| {
        let criteria = AirportCriteria {
            private: true,
            heliports,
            ..AirportCriteria::default()
        };
        let near = db.nearest_airports(WILMINGTON, &criteria, 99);
        near.iter().any(|airport| airport.point.ident == "0DE1")
    };
    assert_eq!([offered(true), offered(false)], [true, false]);

    let navaids = db.navaid_marks(AROUND_WILMINGTON, 9);
    let kinds: Vec<_> = navaids
        .iter()
        .map(|mark| (mark.point.ident.as_str(), mark.kind))
        .collect();
    let expected = [
        ("VCN", NavaidKind::Vortac),
        ("PNE", NavaidKind::Dme),
        ("GX", NavaidKind::Ndb),
    ];
    assert_eq!(kinds, expected);
}

#[test]
fn an_airway_leg_ends_at_points_the_database_knows() {
    let db = Sim3xNavDb::new(Parts {
        waypoints: Some(waypoints()),
        procedures: Some(delaware_pack()),
        ..Parts::default()
    })
    .expect("the parts are sound");
    let vcn = LatLon::new(39.537_672, -74.967_144);
    let [leg] = &db.airway_legs(vcn, 5.0, AirwayLevel::High, 9)[..] else {
        panic!("one leg of a jet route");
    };
    assert_eq!(
        (leg.route.as_str(), leg.minimum_ft),
        ("J42", Some(18_000.0))
    );
    assert_eq!(leg.ends[1].kind, PointKind::Vor);
    assert_eq!(leg.ends[1].khz, Some(115_200));
}

#[test]
fn a_displaced_threshold_is_where_aircraft_land() {
    let db = Sim3xNavDb::default();
    let airport = db.airport("KPHL").expect("Philadelphia is embedded");
    let mut ends = airport.runways.iter().flat_map(|runway| {
        let [a, b] = &runway.ends;
        [(runway, a, b), (runway, b, a)]
    });
    let (runway, end, other) = ends
        .find(|(_, end, _)| end.displaced_ft > 1_000.0)
        .expect("Philadelphia has a displaced threshold");
    let landing_ft = end.threshold.distance_nm(other.threshold) * 6_076.115;
    let expected = runway.length_ft - end.displaced_ft - other.displaced_ft;
    assert!(near(landing_ft, expected, 60.0), "{landing_ft} {expected}");
}

#[test]
fn a_procedure_fix_has_what_the_rest_of_the_database_knows() {
    let db = Sim3xNavDb::new(parts()).expect("every part is sound");
    let heads = db.procedures("ILG");
    let ils = heads.iter().find(|head| head.key == "I01").expect("ILS 01");
    assert_eq!(ils.guidance, ApproachGuidance::Ils);
    let fixes = db.procedure("ILG", "I01", Some("BLARE"));
    let hadin = fixes
        .iter()
        .find(|fix| fix.role == FixRole::Final)
        .expect("a final fix");
    // Of the two fixes of the name, the one here and not the one in Montana.
    assert_eq!(
        (hadin.point.ident.as_str(), hadin.point.region.as_str()),
        ("HADIN", "DE")
    );
    let runway = fixes
        .iter()
        .find(|fix| fix.role == FixRole::MissedApproachPoint)
        .expect("a missed approach point");
    assert_eq!(runway.point.kind, PointKind::Runway);
    assert!(
        runway
            .point
            .elevation_ft
            .is_some_and(|ft| near(ft, 75.0, 5.0))
    );

    let airway = db.airway("V16", "VCN", "ENO");
    assert_eq!(airway[0].khz, Some(115_200));
    assert_eq!(airway.len(), 3);
}

#[test]
fn every_part_adds_what_it_has() {
    let terrain = |at: LatLon| (at.lat_deg > 39.0).then_some(120.0);
    let db = Sim3xNavDb::new(parts().with_terrain(terrain)).expect("every part is sound");
    assert_eq!(db.terrain_ft(WILMINGTON), Some(120.0));
    assert_eq!(db.terrain_ft(LatLon::new(38.0, -75.0)), None);
    let airport = db.airport("KILG").expect("Wilmington");
    assert_eq!((airport.fuel, airport.usage), (Some(true), Usage::Public));
    let told: Vec<_> = airport.frequencies.iter().map(|f| f.khz).collect();
    assert_eq!(told, [125_950], "the pack has its own");
    let strip = db.airport("DE99").expect("a strip of the waypoint pack");
    assert_eq!((strip.city.as_str(), strip.runways.len()), ("Lewes", 0));
    let airspaces = db.airspaces(WILMINGTON, 5.0);
    assert_eq!(
        (airspaces[0].name.as_str(), airspaces[0].ceiling_ft),
        ("WILMINGTON", 2_600.0)
    );
    assert_eq!(db.obstacles(WILMINGTON, 5.0)[0].top_msl_ft, 505.0);

    let editions: Vec<_> = db
        .editions()
        .into_iter()
        .skip(1)
        .map(|e| (e.coverage, e.cycle, e.effective, e.expires))
        .collect();
    let of_cycle = |coverage: &str| {
        let words = [coverage, "2611", "29-OCT-2026", "26-NOV-2026"];
        let [coverage, cycle, effective, expires] = words.map(str::to_owned);
        (coverage, cycle, effective, expires)
    };
    assert_eq!(
        editions[..3],
        ["Navaids and Fixes", "Procedures and Airways", "Airspace"].map(of_cycle)
    );
    assert_eq!(
        (editions[3].0.as_str(), editions[3].2.as_str()),
        ("Obstacles", "26-NOV-2026")
    );
}

#[test]
fn a_damaged_part_is_an_error_or_is_left_out() {
    let damaged = || Parts {
        airspace: Some(b"not an archive".to_vec()),
        ..parts()
    };
    let refused = Sim3xNavDb::new(damaged());
    assert!(matches!(refused, Err(NavDataError::Airspace { .. })));
    let db = Sim3xNavDb::from_parts_that_read(damaged());
    assert!(db.airspaces(WILMINGTON, 99.0).is_empty());
    assert!(!db.procedures("KILG").is_empty());
    assert!(
        db.editions()
            .iter()
            .all(|edition| edition.coverage != "Airspace")
    );

    for (part, bytes) in [("waypoints", 10), ("procedures", 60)] {
        let mut parts = parts();
        let cut = if part == "waypoints" {
            &mut parts.waypoints
        } else {
            &mut parts.procedures
        };
        cut.as_mut().expect("the part is given").truncate(bytes);
        assert!(Sim3xNavDb::new(parts).is_err(), "{part}");
    }
}
