use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use super::Merit;
use crate::demo::{FIELD, FIELD_FT, Flier, point};
use crate::navdata::{Obstacle, PointKind};

/// Long enough for the avionics to look around once more, seconds.
const LOOKS_S: f64 = 6.0;

/// An aircraft high over a place `nm` west of the airport, that flies toward `heading`.
fn high(nm: f64, above_ft: f64, heading: f64) -> Flier {
    let mut flier = Flier::at(270.0, nm, heading);
    flier.altitude_ft = FIELD_FT + above_ft;
    flier.wind = [0.0, 0.0];
    flier
}

fn best(flier: &Flier) -> Option<&str> {
    let best = flier.suite.glide.best.as_ref();
    best.map(|airport| airport.ident.as_str())
}

/// How far the ring lies from the aircraft in each direction.
fn reaches(flier: &Flier) -> Vec<f64> {
    let at = flier.suite.sensed.gps.unwrap().at;
    let ring = flier.suite.glide.ring.iter();
    ring.map(|place| place.distance_nm(at)).collect()
}

#[test]
fn an_obstacle_the_glide_does_not_clear_ends_it_there() {
    let mut flier = high(30.0, 6_000.0, 360.0);
    flier.fly(LOOKS_S);
    let open = reaches(&flier);
    let here = flier.suite.sensed.gps.unwrap().at;
    let tower = |course: f64, nm: f64, height_ft: f64| Obstacle {
        at: here.moved(course, nm),
        top_msl_ft: FIELD_FT + height_ft,
        height_ft,
        lighted: true,
    };
    // A tower in the way to the north, and one to the south that the glide passes over.
    flier.world.obstacles = vec![
        tower(0.0, open[0] - 1.0, 1_500.0),
        tower(180.0, open[18] / 2.0, 300.0),
    ];
    flier.fly(LOOKS_S);
    let now = reaches(&flier);
    let cut = |index: usize| open[index] - now[index];
    assert!((0.8..1.4).contains(&cut(0)), "{}", cut(0));
    for index in [2, 9, 18, 27, 34] {
        assert!(cut(index).abs() < 0.6, "{index}: {}", cut(index));
    }
}

#[test]
fn turning_back_to_an_airport_costs_height() {
    let above_ft = 6.0 * 6_076.0 / Flier::touring().suite.aircraft.glide_ratio + 250.0;
    let mut ahead = high(6.0, above_ft, 90.0);
    ahead.fly(LOOKS_S);
    assert_eq!(best(&ahead), Some("KTST"));
    let mut behind = high(6.0, above_ft, 270.0);
    behind.fly(LOOKS_S);
    assert_eq!(best(&behind), None);
}

#[test]
fn a_longer_runway_is_better_and_height_for_a_circuit_counts_more() {
    let airports = |list: &[(&str, f64)]| {
        let mut flier = high(40.0, 5_000.0, 360.0);
        let here = flier.at;
        flier.world.more = list
            .iter()
            .map(|(ident, nm)| {
                let mut airport = point(ident, PointKind::Airport, 0.0, 0.0);
                airport.at = here.moved(0.0, *nm);
                airport
            })
            .collect();
        flier.fly(LOOKS_S);
        flier
    };
    let farthest = reaches(&airports(&[]))[0];
    let near = farthest * 0.4;
    // The longer of two paved runways, however long the shorter one is.
    let two = airports(&[("KABL", near), ("KCOL", near + 0.5)]);
    assert_eq!(best(&two), Some("KCOL"));
    // Grass with height for a circuit before pavement that is only just reached.
    let two = airports(&[("KDUN", near), ("KCOL", farthest - 0.5)]);
    assert_eq!(best(&two), Some("KDUN"));
}

#[test]
fn pavement_counts_before_length_and_length_before_the_wind() {
    let merit = |hard, length_ft, head_wind_kt| Merit {
        ample: true,
        hard,
        length_ft,
        head_wind_kt,
    };
    let better = |a: Merit, b: Merit| a.against(&b) == Ordering::Greater;
    assert!(better(
        merit(true, 2_500.0, 0.0),
        merit(false, 9_000.0, 20.0)
    ));
    assert!(better(
        merit(true, 6_000.0, 0.0),
        merit(true, 5_900.0, 20.0)
    ));
    assert!(better(merit(true, 6_000.0, 9.0), merit(true, 6_000.0, 3.0)));
}

#[test]
fn an_airport_behind_what_the_glide_does_not_clear_is_out_of_reach() {
    let mut flier = high(6.0, 6_000.0, 90.0);
    flier.fly(LOOKS_S);
    assert_eq!(best(&flier), Some("KTST"));
    flier.world.obstacles = vec![Obstacle {
        at: FIELD.moved(270.0, 2.0),
        top_msl_ft: 9_000.0,
        height_ft: 8_950.0,
        lighted: true,
    }];
    flier.fly(LOOKS_S);
    assert_eq!(best(&flier), None);
}
