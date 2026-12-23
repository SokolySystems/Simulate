//! The database over a whole cycle of real data, which is too large to keep with the
//! sources. The directories are listed in `SIM3X_NAVDATA_DIRS`, separated as in `PATH`; by
//! default the packs are looked for where the tablet's build leaves them.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    AirportMark, AirspaceClass, AirwayLevel, ApproachGuidance, FixRole, NavDb, NavaidKind,
    PointKind, ProcedureFix, ProcedureKind, Site, Surface,
};

use super::Sim3xNavDb;

const WILMINGTON: LatLon = LatLon::new(39.6787, -75.6066);
const PHILADELPHIA: LatLon = LatLon::new(39.8721, -75.2407);

fn open() -> Sim3xNavDb {
    // Fails when a subscriber is set, which then shows the log just as well.
    tracing_subscriber::fmt().with_test_writer().try_init().ok();
    let directories: Vec<PathBuf> = std::env::var_os("SIM3X_NAVDATA_DIRS").map_or_else(
        || {
            vec![
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../target/ipad-bundle-resources"
                )
                .into(),
            ]
        },
        |list| std::env::split_paths(&list).collect(),
    );
    let start = Instant::now();
    let db = Sim3xNavDb::open(&directories);
    tracing::info!("load: {:.1?}", start.elapsed());
    db
}

fn check_airports(db: &Sim3xNavDb) {
    for ident in ["KILG", "KDOV", "KPHL"] {
        let airport = db.airport(ident).expect("a Delaware valley airport");
        let services: Vec<String> = airport
            .frequencies
            .iter()
            .map(|f| format!("{} {:.3}", f.service, f64::from(f.khz) / 1e3))
            .collect();
        tracing::info!("{ident} {}: {}", airport.point.name, services.join(", "));
        assert!(airport.point.towered && !airport.runways.is_empty());
        assert!(services.iter().any(|service| service.starts_with("Tower")));
    }
}

fn check_approaches(db: &Sim3xNavDb) {
    let heads = db.procedures("KILG");
    for head in &heads {
        tracing::info!(
            "KILG {} {:?} from {:?}",
            head.title,
            head.guidance,
            head.transitions
        );
    }
    let ils = heads.iter().filter(|h| h.guidance == ApproachGuidance::Ils);
    let rnav = heads.iter().filter(|h| h.title.starts_with("RNAV"));
    assert!(ils.clone().count() >= 1 && rnav.clone().count() >= 2);
    for head in ils.chain(rnav) {
        let ways_in = head.transitions.iter().map(|name| Some(name.as_str()));
        for transition in ways_in.chain([None]) {
            let fixes = db.procedure("KILG", &head.key, transition);
            let line: Vec<String> = fixes
                .iter()
                .map(|fix| format!("{} {:?} {:?}", fix.point.ident, fix.role, fix.limit))
                .collect();
            tracing::info!("KILG {} {transition:?}: {}", head.title, line.join("; "));
            let count = |role| fixes.iter().filter(|fix| fix.role == role).count();
            assert_eq!(count(FixRole::Final), 1);
            assert_eq!(count(FixRole::MissedApproachPoint), 1);
            assert!(count(FixRole::Missed) >= 1);
            if let Some(name) = transition {
                assert_eq!(fixes[0].point.ident, name);
                assert!(count(FixRole::Initial) >= 1);
            }
        }
    }
}

fn check_airway(db: &Sim3xNavDb) {
    let idents = |from, to| -> Vec<String> {
        let points = db.airway("V16", from, to);
        points.into_iter().map(|point| point.ident).collect()
    };
    let out = idents("ENO", "CYN");
    tracing::info!("V16: {}", out.join(" "));
    assert!(out.len() > 2 && out.contains(&"VCN".to_owned()));
    let back: Vec<String> = idents("CYN", "ENO").into_iter().rev().collect();
    assert_eq!(out, back);
    assert!(db.airway_through("V16", "VCN").len() >= out.len());
}

fn check_airspace(db: &Sim3xNavDb) {
    let near = db.airspaces(PHILADELPHIA, 20.0);
    let shelves: Vec<_> = near
        .iter()
        .filter(|a| a.class == AirspaceClass::B)
        .collect();
    for shelf in &shelves {
        let (floor, ceiling) = (shelf.floor_ft, shelf.ceiling_ft);
        tracing::info!(
            "{}: {floor} to {ceiling} ft, {} corners",
            shelf.name,
            shelf.outline.len()
        );
        assert!(floor < ceiling && ceiling == 7_000.0);
    }
    assert!(shelves.len() >= 5);
    assert_eq!(shelves[0].floor_ft, 0.0, "the airport is under the core");
    let around = db.airspaces(WILMINGTON, 1.0);
    let field = around.iter().find(|a| a.class == AirspaceClass::D);
    let tuned = db.airspace_frequencies(field.expect("the tower's airspace"));
    tracing::info!("around Wilmington: {tuned:?}");
    assert!(tuned.iter().any(|f| f.service == "WILMINGTON Tower"));
}

fn check_marks(db: &Sim3xNavDb) {
    let corners = [225.0, 45.0].map(|course| WILMINGTON.moved(course, 60.0));
    let marks = db.airport_marks(corners, 2_000);
    let count = |is: fn(&AirportMark) -> bool| marks.iter().filter(|mark| is(mark)).count();
    let kinds = [
        ("heliports", count(|m| m.site == Site::Heliport)),
        ("private", count(|m| m.usage.is_restricted())),
        ("public", count(|m| !m.usage.is_restricted())),
        ("serviced", count(|m| m.serviced)),
        ("hard", count(|m| m.surface == Surface::Hard)),
        ("soft", count(|m| m.surface == Surface::Soft)),
        ("with an approach", count(|m| m.instrument)),
    ];
    tracing::info!(?kinds, "airports within 42 nm");
    assert!(kinds.iter().all(|(_, count)| *count > 5), "{kinds:?}");

    let navaids = db.navaid_marks(corners, 99);
    let dupont = navaids.iter().find(|mark| mark.point.ident == "DQO");
    assert_eq!(dupont.map(|mark| mark.kind), Some(NavaidKind::Vortac));

    let legs = db.airway_legs(WILMINGTON, 60.0, AirwayLevel::Low, 400);
    let known = legs.iter().filter(|leg| leg.minimum_ft.is_some()).count();
    tracing::info!(
        legs = legs.len(),
        known,
        "low airway legs with a minimum altitude"
    );
    let minimums = legs.iter().filter_map(|leg| leg.minimum_ft);
    assert!(minimums.clone().count() > 5);
    assert!(minimums.clone().all(|ft| (1_000.0..18_000.0).contains(&ft)));
}

fn time(what: &str, ask: impl Fn() -> usize) {
    const TIMES: u32 = 50;
    let start = Instant::now();
    let found = (0..TIMES).map(|_| ask()).max().unwrap_or_default();
    tracing::info!("{what}: {:.1?} for {found}", start.elapsed() / TIMES);
}

fn measure(db: &Sim3xNavDb) {
    let kinds = [
        PointKind::Airport,
        PointKind::Vor,
        PointKind::Ndb,
        PointKind::Fix,
        PointKind::VisualPoint,
    ];
    let box_of = |reach| [225.0, 45.0].map(|course| WILMINGTON.moved(course, reach));
    let (small, large) = (box_of(141.4), box_of(530.0));
    time("within 200 nm box", || db.within(small, &kinds, 300).len());
    time("within 750 nm box", || db.within(large, &kinds, 300).len());
    time("nearest airport", || {
        db.nearest(PointKind::Airport, WILMINGTON, 1).len()
    });
    time("nearest 25 airports", || {
        db.nearest(PointKind::Airport, WILMINGTON, 25).len()
    });
    time("airspaces within 30 nm", || {
        db.airspaces(WILMINGTON, 30.0).len()
    });
    time("airspaces within 200 nm", || {
        db.airspaces(WILMINGTON, 200.0).len()
    });
    time("airway legs within 200 nm", || {
        db.airway_legs(WILMINGTON, 200.0, AirwayLevel::Low, 400)
            .len()
    });
    time("airports of a map 100 nm wide", || {
        db.airport_marks(box_of(127.0), 90).len()
    });
    time("name search", || {
        db.searching("new", false, WILMINGTON, 20).len()
    });
    time("procedures of Denver", || db.procedures("KDEN").len());
    time("variation", || {
        usize::from(db.variation_deg(WILMINGTON) < 0.0)
    });
}

#[test]
#[ignore = "needs a cycle of compiled navigation data; see SIM3X_NAVDATA_DIRS"]
fn a_real_cycle_has_the_delaware_valley() {
    let db = open();
    for edition in db.editions() {
        tracing::info!("{edition:?}");
    }
    check_airports(&db);
    check_approaches(&db);
    check_airway(&db);
    check_airspace(&db);
    check_marks(&db);
    measure(&db);
}

#[test]
#[ignore = "needs a cycle of compiled navigation data; see SIM3X_NAVDATA_DIRS"]
fn every_procedure_of_a_real_cycle_can_be_flown() {
    let db = open();
    let (mut procedures, mut transitions, mut broken) = (0, 0, Vec::new());
    for airport in db.airports.records() {
        let ident = airport.ids.primary.to_string();
        let heads = db.procedures(&ident);
        let keys: BTreeSet<&str> = heads.iter().map(|head| head.key.as_str()).collect();
        assert_eq!(keys.len(), heads.len(), "{ident}: keys are unique");
        procedures += heads.len();
        for head in &heads {
            let ways_in = head.transitions.iter().map(|name| Some(name.as_str()));
            transitions += ways_in.len();
            for transition in ways_in.chain([None]) {
                let fixes = db.procedure(&ident, &head.key, transition);
                // A procedure whose fixes are all in its transitions needs one chosen.
                let is_flown = match (head.kind, transition) {
                    (ProcedureKind::Approach, _) => is_whole_approach(&fixes),
                    (_, Some(_)) => !fixes.is_empty(),
                    (_, None) => !fixes.is_empty() || !head.transitions.is_empty(),
                };
                if !is_flown {
                    broken.push(format!("{ident} {} {transition:?}", head.title));
                }
            }
        }
    }
    tracing::info!(procedures, transitions, ?broken, "procedures");
    assert!(procedures > 10_000);
    assert!(broken.is_empty());
}

/// Whether `fixes` come to one final fix, then to one missed approach point, and have
/// nothing but the missed approach after it.
fn is_whole_approach(fixes: &[ProcedureFix]) -> bool {
    let places = |role| {
        let numbered = fixes.iter().enumerate();
        let of_role = numbered.filter(move |(_, fix)| fix.role == role);
        of_role.map(|(place, _)| place).collect::<Vec<_>>()
    };
    let (finals, points) = (places(FixRole::Final), places(FixRole::MissedApproachPoint));
    let missed = places(FixRole::Missed);
    let after = |point: usize| (point + 1..fixes.len()).eq(missed.iter().copied());
    matches!((&finals[..], &points[..]), ([last], [point]) if last < point && after(*point))
}
