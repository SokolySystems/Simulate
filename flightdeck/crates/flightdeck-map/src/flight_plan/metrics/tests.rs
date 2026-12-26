use super::*;

const KEWR: LatLon = LatLon::new(40.692_5, -74.168_7);
const KSEA: LatLon = LatLon::new(47.450_2, -122.308_8);

fn division(longest_nm: f64, min_parts: usize, max_parts: usize) -> LegDivision {
    LegDivision {
        longest_nm,
        min_parts,
        max_parts,
    }
}

#[test]
fn a_leg_is_divided_into_equal_parts_that_are_short_enough() {
    let ends = divide_leg(Sphere::EARTH, KEWR, KSEA, division(250.0, 2, 32));
    assert_eq!((ends.first(), ends.last()), (Some(&KEWR), Some(&KSEA)));
    let parts: Vec<f64> = ends
        .windows(2)
        .map(|pair| Sphere::EARTH.distance_nm(pair[0], pair[1]))
        .collect();
    let whole_nm = Sphere::EARTH.distance_nm(KEWR, KSEA);
    assert!((parts.iter().sum::<f64>() - whole_nm).abs() < 1e-6);
    for part in &parts {
        assert!((part - parts[0]).abs() < 1e-6 && *part <= 250.0, "{part}");
    }
    assert_eq!(parts.len(), (whole_nm / 250.0).ceil() as usize);
}

#[test]
fn the_number_of_parts_stays_in_its_limits() {
    let parts = |division| divide_leg(Sphere::EARTH, KEWR, KSEA, division).len() - 1;
    assert_eq!(parts(division(1.0, 1, 24)), 24);
    assert_eq!(parts(division(9_000.0, 3, 24)), 3);
    assert_eq!(parts(division(f64::NAN, 5, 2)), 2);
    let parked = divide_leg(Sphere::EARTH, KEWR, KEWR, division(25.0, 1, 24));
    assert_eq!(parked, [KEWR, KEWR]);
}
