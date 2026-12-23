//! What the avionics get from a line.

use sim3x_avionics::Suite;
use sim3x_avionics::sensed::{NavGuidance, Sensed, Servos};

use super::Tree;
use crate::{ProtocolError, Record, Sensing, definitions, settings};

fn sensed(tree: &Tree) -> Sensed {
    Sensing::default().sense(&tree.record(), Servos::default(), 1.0, 0.02)
}

#[test]
fn flightgear_is_given_the_files_as_they_are_written_here() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("flightgear/Protocol");
    for definition in definitions() {
        let path = folder.join(definition.name);
        if std::env::var_os("SIM3X_WRITE_PROTOCOL").is_some() {
            std::fs::write(&path, &definition.text).unwrap();
        }
        let kept = std::fs::read_to_string(&path).unwrap();
        assert_eq!(kept, definition.text, "{}", path.display());
    }
}

#[test]
fn every_reading_finds_its_place() {
    let sensed = sensed(&Tree::flying());
    let air = sensed.air.unwrap();
    assert_eq!([air.ias_kt, air.pressure_alt_ft], [104.0, 3_450.0]);
    assert_eq!(air.oat_c, Some(8.5));
    let attitude = sensed.attitude.unwrap();
    assert_eq!([attitude.pitch_deg, attitude.roll_deg], [2.5, -10.0]);
    assert_eq!(attitude.heading_deg, Some(57.0));
    assert!((attitude.lateral_g - 0.1).abs() < 1e-9);
    assert!((attitude.normal_g - 1.0).abs() < 1e-9);
    let gps = sensed.gps.unwrap();
    assert_eq!([gps.at.lat_deg, gps.at.lon_deg], [39.1295, -75.466]);
    assert_eq!([gps.track_deg, gps.vertical_fpm], [41.0, 300.0]);
    assert_eq!(sensed.utc_s, Some(1_777_915_205.0));
    assert_eq!(sensed.engine.rpm, Some(2_310.0));
    assert!((sensed.engine.flaps_deg.unwrap() - 10.0).abs() < 1e-6);
    assert_eq!(
        sensed.engine.pitch_trim,
        Some(-0.1),
        "positive is nose up here"
    );
    assert!(sensed.servos.available && !sensed.on_ground);
}

#[test]
fn what_the_aircraft_lacks_is_missing_and_not_zero() {
    let sensed = sensed(&Tree::flying());
    assert_eq!(sensed.engine.oil_psi, None);
    assert_eq!(sensed.engine.fuel_left_gal, None);
    assert_eq!(sensed.nav, [None, None]);
    assert_eq!(sensed.traffic, Some(Vec::new()));
    let mut tree = Tree::flying();
    tree.set("/orientation/pitch-deg", "");
    tree.set("/instrumentation/altimeter/pressure-alt-ft", "nan");
    let sensed = super::reading::sensed(&tree);
    assert!(sensed.attitude.is_none() && sensed.air.is_none());
}

#[test]
fn a_localizer_and_a_range_guide_as_the_avionics_expect() {
    let mut tree = Tree::flying();
    for (name, value) in [
        ("in-range", "true"),
        ("nav-loc", "true"),
        ("nav-id", "IDOV"),
        ("frequencies/selected-mhz", "110.300003"),
        ("radials/target-radial-deg", "5"),
        ("radials/actual-deg", "187"),
        ("gs-in-range", "true"),
        ("gs-needle-deflection-deg", "-0.3"),
    ] {
        tree.set(&format!("/instrumentation/nav[0]/{name}"), value);
    }
    for (name, value) in [
        ("in-range", "true"),
        ("nav-loc", "false"),
        ("frequencies/selected-mhz", "113.4"),
        ("radials/actual-deg", "-20"),
    ] {
        tree.set(&format!("/instrumentation/nav[1]/{name}"), value);
    }
    tree.set("/instrumentation/dme/in-range", "true");
    tree.set("/instrumentation/dme/frequencies/selected-mhz", "113.4");
    tree.set("/instrumentation/dme/indicated-distance-nm", "7.5");
    let [localizer, range] = sensed(&tree).nav.map(Option::unwrap);
    assert_eq!((localizer.khz, localizer.ident.as_str()), (110_300, "IDOV"));
    // South-west of the runway's line, flying north: the beam is to the right.
    let expected = NavGuidance::Localizer {
        course_deg: 17.0,
        right_deg: 2.0,
        up_deg: Some(-0.3),
    };
    assert_eq!(localizer.guidance, expected);
    assert_eq!(localizer.dme_nm, None);
    assert_eq!(range.guidance, NavGuidance::Vor { radial_deg: 340.0 });
    assert_eq!(range.dme_nm, Some(7.5));
}

#[test]
fn a_blinking_marker_is_received_until_it_stays_dark() {
    let mut sensing = Sensing::default();
    let mut tree = Tree::flying();
    let mut hears = |lit: bool, dt_s| {
        tree.set("/instrumentation/marker-beacon/middle", lit);
        sensing
            .sense(&tree.record(), Servos::default(), 1.0, dt_s)
            .marker
    };
    assert_eq!(hears(false, 0.02), None);
    assert_eq!(hears(true, 0.02), Some(1));
    assert_eq!(hears(false, 0.4), Some(1), "between two blinks");
    assert_eq!(hears(false, 0.4), None);
}

#[test]
fn a_line_that_is_not_whole_or_not_ours_is_refused() {
    let line = Tree::flying().line();
    let cut = Record::read(&line.as_bytes()[..90]);
    assert_eq!(cut, Err(ProtocolError::CutOff { length: 90 }));
    let other = Record::read(b"FG1,2.5,3\n");
    assert_eq!(other, Err(ProtocolError::Foreign));
    let short = line.replacen('\t', "", 1);
    let refused = Record::read(short.as_bytes());
    assert!(
        matches!(refused, Err(ProtocolError::Values { expected, found }) if found + 1 == expected)
    );
}

#[test]
fn the_radios_and_the_code_go_back_as_flightgear_writes_them() {
    let mut suite = Suite::new(sim3x_avionics::aircraft::c172s("N642SP"));
    suite.radios.transponder.set_code(0o4_271).unwrap();
    let line = settings(&suite);
    let words: Vec<f64> = line
        .trim_end()
        .split('\t')
        .map(|w| w.parse().unwrap())
        .collect();
    let [_, input, taken] = definitions();
    assert_eq!(words.len(), taken.text.matches("<chunk>").count());
    assert_eq!(input.text.matches("<chunk>").count(), 3);
    let com = f64::from(suite.radios.com[0].active_khz) / 1_000.0;
    assert_eq!(words[0], com);
    assert_eq!(words[8], 4_271.0);
    assert_eq!(words[9], suite.selections.baro_inhg);
}
