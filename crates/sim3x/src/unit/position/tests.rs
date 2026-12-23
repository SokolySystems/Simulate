use super::{WGS84, on_datum, written};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::suite::settings::{LocationFormat, MapDatum, PositionSetup};

fn setup(format: LocationFormat, datum: MapDatum) -> PositionSetup {
    PositionSetup { format, datum }
}

/// The tower of Toronto, whose place on the grid is well known.
const TOWER: LatLon = LatLon::new(43.642_567, -79.387_139);

#[test]
fn a_position_is_written_in_every_format() {
    let shown = |format| written(TOWER, setup(format, MapDatum::Wgs84)).join(" ");
    assert_eq!(shown(LocationFormat::Degrees), "N43.64257° W079.38714°");
    assert_eq!(shown(LocationFormat::Minutes), "N43°38.554' W079°23.228'");
    assert_eq!(
        shown(LocationFormat::Seconds),
        "N43°38'33.2\" W079°23'13.7\""
    );
    assert_eq!(shown(LocationFormat::Grid), "17T 0630084 4833439");
}

#[test]
fn minutes_and_seconds_never_reach_sixty() {
    let near = LatLon::new(-9.999_999_9, 9.999_999_9);
    let shown = |format| written(near, setup(format, MapDatum::Wgs84)).join(" ");
    assert_eq!(shown(LocationFormat::Minutes), "S10°00.000' E010°00.000'");
    assert_eq!(
        shown(LocationFormat::Seconds),
        "S10°00'00.0\" E010°00'00.0\""
    );
}

#[test]
fn the_grid_has_its_exceptions_and_its_poles() {
    let shown = |lat, lon| {
        written(
            LatLon::new(lat, lon),
            setup(LocationFormat::Grid, MapDatum::Wgs84),
        )
    };
    // Bergen is in the widened zone and Svalbard has none of the even ones.
    assert!(shown(60.39, 5.32)[0].starts_with("32V "));
    assert!(shown(78.2, 15.6)[0].starts_with("33X "));
    assert_eq!(shown(90.0, 0.0), ["Z 2000000", "2000000"]);
    // The south pole's station, and a point the zones of the other side begin at.
    assert_eq!(shown(-90.0, -1.0), ["A 2000000", "2000000"]);
    assert_eq!(shown(-85.0, 0.0), ["B 2000000", "2555457"]);
    assert_eq!(shown(0.0, 3.0), ["31N 0500000", "0000000"]);
    assert!(shown(-0.000_01, 3.0)[1].starts_with("9999999"));
}

/// Both origins are published on their own datum and on the world's. The mean shifts are
/// good to what the report states of them, a few tens of metres.
#[test]
fn a_datum_moves_a_position_as_surveyed() {
    let near = |datum, world: LatLon, local: LatLon, stated_m: [f64; 3]| {
        let (found, _) = on_datum(world, datum);
        let off_m = found.distance_nm(local) * 1_852.0;
        let good_to = stated_m.iter().map(|m| m * m).sum::<f64>().sqrt();
        assert!(off_m < good_to, "{datum:?}: {off_m} m");
        // Without the shift it would be several times as far off.
        assert!(world.distance_nm(local) * 1_852.0 > 4.0 * good_to);
    };
    let greenwich = LatLon::new(51.477_811, -0.001_475);
    let transit = LatLon::new(51.0 + 28.0 / 60.0 + 38.0 / 3_600.0, 0.0);
    near(MapDatum::Osgb36, greenwich, transit, [10.0, 10.0, 15.0]);
    let tokyo = LatLon::new(
        35.0 + 39.0 / 60.0 + 29.157_2 / 3_600.0,
        139.0 + 44.0 / 60.0 + 28.886_9 / 3_600.0,
    );
    let on_its_own = LatLon::new(
        35.0 + 39.0 / 60.0 + 17.514_8 / 3_600.0,
        139.0 + 44.0 / 60.0 + 40.502 / 3_600.0,
    );
    near(MapDatum::Tokyo, tokyo, on_its_own, [20.0, 5.0, 20.0]);
}

#[test]
fn a_position_moved_to_a_datum_is_the_same_place() {
    for datum in [
        MapDatum::Nad83,
        MapDatum::Nad27,
        MapDatum::European1950,
        MapDatum::Osgb36,
        MapDatum::Tokyo,
    ] {
        let (moved, ellipsoid) = on_datum(TOWER, datum);
        let (_, shift) = super::shape(datum);
        let [x, y, z] = ellipsoid.centred(moved);
        let back = WGS84.beneath([x + shift[0], y + shift[1], z + shift[2]]);
        let off_m = back.distance_nm(TOWER) * 1_852.0;
        // The height between the ellipsoids is left out, which moves a position by less
        // than a tenth of the last figure that is written: a thousandth of a minute.
        assert!(off_m < 0.185, "{datum:?}: {off_m} m");
    }
}
