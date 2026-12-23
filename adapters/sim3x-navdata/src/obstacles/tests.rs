use sim3x_avionics::earth::LatLon;

use super::Obstacles;
use crate::error::NavDataError;

const HEADING: &str = "  CURRENCY DATE = 11/26/26\n\
OAS#      V CO ST CITY             LATITUDE     LONGITUDE     OBSTACLE             AGL   AMSL LT ACC MAR FAA\n";

/// A line laid out column by column as the file's description gives them.
fn line(
    latitude: &str,
    longitude: &str,
    height: &str,
    top: &str,
    light: &str,
    action: &str,
) -> String {
    let line = format!(
        "10-000123 O US DE {:<16} {latitude} {longitude} {:<18} 1 {height} {top} {light} 4 D M \
         {:<14} {action} 2026123",
        "WILMINGTON", "TOWER", "1998AEA00512OE"
    );
    assert_eq!(line.len(), 127, "a record is 127 columns wide");
    line
}

#[test]
fn a_record_is_read_by_its_columns() {
    let text = format!(
        "{HEADING}{}\r\n{}\n",
        line("39 45 30.00N", "075 32 15.50W", "00310", "00505", "R", "A"),
        line("39 40 00.00N", "075 30 00.00W", "00199", "00230", "N", "C"),
    );
    let obstacles = Obstacles::read(text.as_bytes()).expect("two records");
    assert_eq!(obstacles.len(), 2);
    let near = obstacles.near(LatLon::new(39.76, -75.54), 3.0);
    assert_eq!(near.len(), 1);
    let tower = near[0];
    assert!((tower.at.lat_deg - (39.0 + 45.5 / 60.0)).abs() < 1e-9);
    assert!((tower.at.lon_deg + (75.0 + 32.0 / 60.0 + 15.5 / 3_600.0)).abs() < 1e-9);
    assert_eq!((tower.height_ft, tower.top_msl_ft), (310.0, 505.0));
    assert!(tower.lighted);

    let both = obstacles.near(LatLon::new(39.67, -75.5), 20.0);
    let lighted: Vec<bool> = both.iter().map(|obstacle| obstacle.lighted).collect();
    assert_eq!(lighted, [false, true], "nearest first");
    assert_eq!(obstacles.edition().effective, "26-NOV-2026");
}

#[test]
fn an_obstacle_that_was_taken_down_is_left_out() {
    let text = [
        line("39 45 30.00N", "075 32 15.50W", "00310", "00505", "R", "D"),
        line("39 45 30.00N", "075 32 15.50W", "00200", "00395", "U", "A"),
    ]
    .join("\n");
    let obstacles = Obstacles::read(text.as_bytes()).expect("one record stands");
    assert_eq!(obstacles.len(), 1);
    assert!(!obstacles.near(LatLon::new(39.76, -75.54), 3.0)[0].lighted);
}

#[test]
fn a_file_of_another_layout_is_refused() {
    // With its heights one field to the left, the height above sea level stands where the
    // height above the ground should.
    let moved = line("39 45 30.00N", "075 32 15.50W", "00310", "00505", "R", "A");
    let moved = format!("{}{}", &moved[..74], &moved[80..]);
    for text in [HEADING, moved.as_str(), ""] {
        let refused = Obstacles::read(text.as_bytes());
        assert!(
            matches!(refused, Err(NavDataError::Obstacles { .. })),
            "{text}"
        );
    }
}
