use super::{Place, Places};
use crate::grid::Bounds;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind, UserSymbol};

const HERE: LatLon = LatLon::new(40.0, -75.0);

fn place(ident: &str, kind: PointKind, east_nm: f64) -> Place {
    Place {
        point: NavPoint {
            ident: ident.to_owned(),
            name: String::new(),
            region: String::new(),
            kind,
            at: HERE.moved(90.0, east_nm),
            elevation_ft: None,
            khz: None,
            longest_runway_ft: None,
            towered: false,
            symbol: UserSymbol::Waypoint,
        },
        city: String::new(),
        unlisted: false,
    }
}

fn airport(ident: &str, east_nm: f64, runway_ft: f64, towered: bool) -> Place {
    let mut place = place(ident, PointKind::Airport, east_nm);
    place.point.longest_runway_ft = Some(runway_ft);
    place.point.towered = towered;
    place
}

fn idents(points: &[NavPoint]) -> Vec<&str> {
    points.iter().map(|point| point.ident.as_str()).collect()
}

fn around(radius_nm: f64) -> Bounds {
    Bounds::around(HERE, radius_nm)
}

#[test]
fn the_more_important_come_first_and_survive_a_limit() {
    let db = Places::new(vec![
        place("FIXXX", PointKind::Fix, 1.0),
        place("NDB", PointKind::Ndb, 2.0),
        airport("SHORT", 3.0, 2_000.0, false),
        place("VOR", PointKind::Vor, 4.0),
        airport("LONG", 5.0, 8_000.0, false),
        airport("TOWER", 6.0, 4_000.0, true),
        airport("BOTH", 7.0, 12_000.0, true),
    ]);
    let every = [
        PointKind::Fix,
        PointKind::Ndb,
        PointKind::Vor,
        PointKind::Airport,
        PointKind::Airport,
    ];
    let ranked = ["BOTH", "TOWER", "LONG", "VOR", "SHORT", "NDB", "FIXXX"];
    assert_eq!(idents(&db.within(&around(20.0), &every, 99)), ranked);
    assert_eq!(idents(&db.within(&around(20.0), &every, 4)), ranked[..4]);
    assert_eq!(
        idents(&db.within(&around(4.5), &[PointKind::Vor], 9)),
        ["VOR"]
    );
    assert!(db.within(&around(20.0), &every, 0).is_empty());
    assert!(db.within(&around(20.0), &[], 9).is_empty());
}

#[test]
fn an_identifier_is_shared_and_the_nearest_comes_first() {
    let mut far = place("AB", PointKind::Ndb, 300.0);
    far.point.name = "Far".to_owned();
    let db = Places::new(vec![
        far,
        place("ABCDE", PointKind::Fix, 9.0),
        place("AB", PointKind::Vor, 20.0),
        place("AC", PointKind::Fix, 1.0),
    ]);
    let named = db.named("AB", HERE);
    assert_eq!(
        named.iter().map(|point| point.kind).collect::<Vec<_>>(),
        [PointKind::Vor, PointKind::Ndb]
    );
    assert_eq!(idents(&db.starting_with("AB", HERE, 2)), ["ABCDE", "AB"]);
    assert!(db.starting_with("", HERE, 9).is_empty());
    assert!(db.named("ABC", HERE).is_empty());
    let there = HERE.moved(90.0, 300.1);
    let called = db.called_at("AB", there).expect("the far one is there");
    assert_eq!(called.point.name, "Far");
    assert!(db.called_at("AB", HERE).is_none());
}

#[test]
fn names_and_cities_are_searched_apart_and_without_regard_to_case() {
    let mut newark = place("KEWR", PointKind::Airport, 80.0);
    newark.point.name = "Newark Liberty International".to_owned();
    newark.city = "Newark".to_owned();
    let mut field = place("4N1", PointKind::Airport, 10.0);
    field.point.name = "Greenwood Lake".to_owned();
    field.city = "West Milford, near Newark".to_owned();
    let db = Places::new(vec![newark, field]);
    assert_eq!(idents(&db.searching(" newARK", false, HERE, 9)), ["KEWR"]);
    assert_eq!(
        idents(&db.searching("newark", true, HERE, 9)),
        ["4N1", "KEWR"]
    );
    assert!(db.searching(" ", true, HERE, 9).is_empty());
}

#[test]
fn what_is_not_listed_is_found_by_name_but_never_offered() {
    let mut strip = airport("00XX", 1.0, 9_000.0, false);
    strip.unlisted = true;
    let db = Places::new(vec![strip, airport("KAAA", 50.0, 3_000.0, false)]);
    assert_eq!(idents(&db.nearest(PointKind::Airport, HERE, 5)), ["KAAA"]);
    assert_eq!(idents(&db.named("00XX", HERE)), ["00XX"]);
    let mapped = db.within(&around(99.0), &[PointKind::Airport], 9);
    assert_eq!(idents(&mapped), ["KAAA", "00XX"]);
}

#[test]
fn a_radio_site_is_near_but_has_no_identifier_of_its_own() {
    let mut site = place("ZNY", PointKind::Centre, 1.0);
    site.point.name = "Lancaster".to_owned();
    let db = Places::new(vec![site]);
    assert_eq!(idents(&db.nearest(PointKind::Centre, HERE, 5)), ["ZNY"]);
    assert!(db.named("ZNY", HERE).is_empty());
    assert!(db.searching("lancaster", false, HERE, 9).is_empty());
}
