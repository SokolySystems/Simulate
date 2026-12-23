use super::{Bounds, Grid};
use sim3x_avionics::earth::LatLon;

fn scattered() -> Vec<LatLon> {
    // A low-discrepancy scatter over the whole sphere, the poles and 180 degrees included.
    let mut places: Vec<LatLon> = (0..4_000_u32)
        .map(|n| {
            let up = (f64::from(n) * 0.754_877_666).fract() * 2.0 - 1.0;
            let round = (f64::from(n) * 0.569_840_29).fract() * 360.0 - 180.0;
            LatLon::new(up.asin().to_degrees(), round)
        })
        .collect();
    places.extend([
        LatLon::new(90.0, 0.0),
        LatLon::new(-90.0, 0.0),
        LatLon::new(10.0, 180.0),
        LatLon::new(10.0, -180.0),
    ]);
    places
}

fn grid_of(places: &[LatLon]) -> Grid {
    Grid::new((0_u32..).zip(places.iter().copied()))
}

const VANTAGES: [LatLon; 6] = [
    LatLon::new(39.68, -75.61),
    LatLon::new(89.9, 40.0),
    LatLon::new(-88.0, -120.0),
    LatLon::new(10.2, 179.8),
    LatLon::new(-15.0, -179.9),
    LatLon::new(0.0, 0.0),
];

#[test]
fn nearest_agrees_with_measuring_every_place() {
    let places = scattered();
    let grid = grid_of(&places);
    for near in VANTAGES {
        let mut every: Vec<f64> = places.iter().map(|at| at.distance_nm(near)).collect();
        every.sort_by(f64::total_cmp);
        let found = grid.nearest(near, 25, |item| places.get(item as usize).copied());
        let distances: Vec<f64> = found.iter().map(|(distance, _)| *distance).collect();
        assert_eq!(distances, every[..25], "near {near:?}");
    }
}

#[test]
fn nearest_goes_round_the_world_for_the_last_place() {
    let places = [LatLon::new(-39.0, 105.0)];
    let found = grid_of(&places).nearest(LatLon::new(39.0, -75.0), 3, |_| Some(places[0]));
    assert_eq!(found.len(), 1);
    assert!(found[0].0 > 10_700.0, "{found:?}");
}

#[test]
fn a_box_holds_every_place_within_its_radius() {
    let places = scattered();
    let grid = grid_of(&places);
    for near in VANTAGES {
        for radius in [30.0, 400.0, 2_500.0] {
            let bounds = Bounds::around(near, radius);
            let wanted = (0_u32..)
                .zip(&places)
                .filter(|(_, at)| at.distance_nm(near) <= radius);
            let about: Vec<u32> = grid.about(&bounds).collect();
            for (item, at) in wanted {
                assert!(about.contains(&item), "{at:?} within {radius} of {near:?}");
                assert!(bounds.contains(*at), "{at:?} within {radius} of {near:?}");
            }
        }
    }
}

#[test]
fn a_cell_is_never_visited_twice() {
    let places = scattered();
    let grid = grid_of(&places);
    let mut about: Vec<u32> = grid
        .about(&Bounds::around(LatLon::new(85.0, 10.0), 1_000.0))
        .collect();
    let visited = about.len();
    about.sort_unstable();
    about.dedup();
    assert_eq!(about.len(), visited);
}

#[test]
fn corners_either_side_of_the_180th_meridian_make_one_box() {
    let bounds = Bounds::between(LatLon::new(-5.0, 175.0), LatLon::new(5.0, -170.0));
    assert!(bounds.contains(LatLon::new(0.0, 179.0)));
    assert!(bounds.contains(LatLon::new(0.0, -179.0)));
    assert!(!bounds.contains(LatLon::new(0.0, -160.0)));
    assert!(!bounds.contains(LatLon::new(0.0, 0.0)));
    assert!(bounds.meets(&Bounds::around(LatLon::new(0.0, -169.0), 120.0)));
    assert!(!bounds.meets(&Bounds::around(LatLon::new(0.0, -160.0), 120.0)));
}
