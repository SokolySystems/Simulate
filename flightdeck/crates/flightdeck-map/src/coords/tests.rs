use super::*;
use great_circle::{LatLon, Sphere};

fn values(lat: f64, lon: f64) -> Vec<String> {
    format_coordinate_options(lat, lon, true)
        .into_iter()
        .map(|option| option.value)
        .collect()
}

fn value(lat: f64, lon: f64, format: CoordinateFormat) -> String {
    format_coordinate_options(lat, lon, true)
        .into_iter()
        .find(|option| option.format == format)
        .map(|option| option.value)
        .expect("format applies on the Earth")
}

#[test]
fn reference_point_reads_the_same_in_all_six_formats() {
    // The centre of the one-metre square 13T DE 55951 74832.
    assert_eq!(
        values(40.422_957_4, -105.519_250_6),
        [
            "40.42°N/105.52°W",
            "40°25.38'N/105°31.16'W",
            "40°25'23\"N/105°31'09\"W",
            "13TDE559748",
            "13TDE55957483",
            "13TDE5595174832",
        ]
    );
}

#[test]
fn eiffel_tower_reads_correctly() {
    assert_eq!(
        values(48.8584, 2.2945),
        [
            "48.86°N/2.29°E",
            "48°51.50'N/2°17.67'E",
            "48°51'30\"N/2°17'40\"E",
            "31UDQ482119",
            "31UDQ48251195",
            "31UDQ4825211954",
        ]
    );
}

#[test]
fn options_carry_titles_and_one_default() {
    let options = format_coordinate_options(48.8584, 2.2945, true);
    let titles: Vec<&str> = options.iter().map(|o| o.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "DD.dd°",
            "DD°MM.mm",
            "DD°MM'SS\"",
            "MGRS, 6-digit",
            "MGRS, 8-digit",
            "MGRS, 10-digit",
        ]
    );
    let defaults: Vec<CoordinateFormat> = options
        .iter()
        .filter(|o| o.is_default)
        .map(|o| o.format)
        .collect();
    assert_eq!(defaults, [CoordinateFormat::DEFAULT]);
    assert_eq!(
        format_coordinate(48.8584, 2.2945).as_deref(),
        Some("48°51.50'N/2°17.67'E")
    );
}

#[test]
fn minutes_and_seconds_carry_into_the_next_unit() {
    // 39°59.996' rounds to 40°00.00', and 73°59'59.8" to 74°00'00".
    let lat = 39.0 + 59.996 / 60.0;
    let lon = -(73.0 + 59.0 / 60.0 + 59.8 / 3600.0);
    assert_eq!(
        value(lat, lon, CoordinateFormat::DegreesMinutes),
        "40°00.00'N/74°00.00'W"
    );
    assert_eq!(
        value(lat, lon, CoordinateFormat::DegreesMinutesSeconds),
        "40°00'00\"N/74°00'00\"W"
    );
    // Only the seconds carry: 10°20'59.7" is 10°21'00".
    let lat = 10.0 + 20.0 / 60.0 + 59.7 / 3600.0;
    assert_eq!(
        value(lat, 0.0, CoordinateFormat::DegreesMinutesSeconds),
        "10°21'00\"N/0°00'00\"E"
    );
    assert_eq!(
        value(89.999_999, 179.999_999, CoordinateFormat::DegreesMinutes),
        "90°00.00'N/180°00.00'E"
    );
}

#[test]
fn magnitudes_that_round_to_zero_have_no_south_or_west() {
    assert_eq!(
        value(-0.001, -0.001, CoordinateFormat::DecimalDegrees),
        "0.00°N/0.00°E"
    );
    assert_eq!(
        value(-0.001, -0.001, CoordinateFormat::DegreesMinutes),
        "0°00.06'S/0°00.06'W"
    );
}

#[test]
fn longitudes_wrap_across_the_date_line() {
    assert_eq!(normalize_longitude_deg(180.0), -180.0);
    assert_eq!(normalize_longitude_deg(-180.0), -180.0);
    assert_eq!(normalize_longitude_deg(190.0), -170.0);
    assert_eq!(normalize_longitude_deg(-190.0), 170.0);
    assert_eq!(normalize_longitude_deg(540.0), -180.0);
    // One ulp below -180 wraps to just under 180, which rounds to 180 itself.
    assert_eq!(normalize_longitude_deg(-180.000_000_000_000_03), -180.0);

    assert_eq!(values(10.0, 180.0), values(10.0, -180.0));
    assert_eq!(values(10.0, 190.0), values(10.0, -170.0));
    assert!(value(10.0, 180.0, CoordinateFormat::Mgrs10Digit).starts_with("01P"));
    assert!(value(10.0, 179.999_999, CoordinateFormat::Mgrs10Digit).starts_with("60P"));
}

#[test]
fn polar_quadrants_use_ups_squares() {
    for (lat, lon, square) in [
        (85.0, 45.0, "ZFD9276707232"),
        (85.0, -45.0, "YUD0723207232"),
        (-85.0, 45.0, "BFR9276792767"),
        (-85.0, -45.0, "AUR0723292767"),
        (90.0, 0.0, "ZAH0000000000"),
        (-90.0, 0.0, "BAN0000000000"),
    ] {
        assert_eq!(value(lat, lon, CoordinateFormat::Mgrs10Digit), square);
    }
    assert!(value(83.999_9, 0.0, CoordinateFormat::Mgrs10Digit).starts_with("31X"));
    assert!(value(84.000_1, 0.0, CoordinateFormat::Mgrs10Digit).starts_with('Z'));
    assert!(value(-79.999_9, 0.0, CoordinateFormat::Mgrs10Digit).starts_with("31C"));
    assert!(value(-80.000_1, 0.0, CoordinateFormat::Mgrs10Digit).starts_with('B'));
}

#[test]
fn near_the_poles_only_the_reference_that_reads_as_nothing_else_is_written() {
    let formats = |lat: f64| -> Vec<CoordinateFormat> {
        format_coordinate_options(lat, 0.0, true)
            .into_iter()
            .map(|option| option.format)
            .collect()
    };
    for lat in [84.000_1, 90.0, -80.000_1, -90.0] {
        assert_eq!(
            formats(lat),
            [
                CoordinateFormat::DecimalDegrees,
                CoordinateFormat::DegreesMinutes,
                CoordinateFormat::DegreesMinutesSeconds,
                CoordinateFormat::Mgrs10Digit,
            ],
            "{lat}"
        );
    }
    for lat in [83.999_9, 0.0, -79.999_9] {
        assert_eq!(formats(lat), CoordinateFormat::ALL, "{lat}");
    }
}

#[test]
fn equator_belongs_to_the_northern_square_whatever_the_sign_of_zero() {
    for lat in [0.0, -0.0, 1e-300, -1e-20, 1e-14, -1e-10] {
        assert_eq!(
            value(lat, 3.0, CoordinateFormat::Mgrs10Digit),
            "31NEA0000000000"
        );
    }
    assert_eq!(
        value(-1e-5, 3.0, CoordinateFormat::Mgrs10Digit),
        "31MEV0000099998"
    );
}

#[test]
fn positions_off_the_globe_have_no_format() {
    for (lat, lon) in [
        (f64::NAN, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (0.0, f64::NEG_INFINITY),
        (90.000_1, 0.0),
        (-91.0, 0.0),
    ] {
        assert!(format_coordinate_options(lat, lon, true).is_empty());
        assert_eq!(format_coordinate(lat, lon), None);
    }
}

#[test]
fn other_bodies_have_no_grid_reference() {
    let formats: Vec<CoordinateFormat> = format_coordinate_options(18.65, 226.2, false)
        .into_iter()
        .map(|option| option.format)
        .collect();
    assert_eq!(
        formats,
        [
            CoordinateFormat::DecimalDegrees,
            CoordinateFormat::DegreesMinutes,
            CoordinateFormat::DegreesMinutesSeconds,
        ]
    );
}

/// A panic in the conversion library would end the app, so every zone and band edge is walked
/// from both sides at every precision, with a grid over the rest of the globe.
#[test]
fn every_position_on_the_earth_has_a_well_formed_grid_reference() {
    let near = |centre: f64| {
        [0.0, 1e-15, 1e-13, 1e-11, 1e-9, 1e-7, 1e-4]
            .into_iter()
            .flat_map(move |offset| [centre - offset, centre + offset])
    };
    let edge_lats = (-80..=80)
        .step_by(8)
        .map(f64::from)
        .chain([-90.0, 84.0, 90.0])
        .flat_map(near);
    let edge_lons: Vec<f64> = (-180..=180)
        .step_by(3)
        .map(f64::from)
        .flat_map(near)
        .collect();
    let grid_lats = (-180..=180).map(|half| f64::from(half) * 0.5);
    let grid_lons: Vec<f64> = (-180..180).map(f64::from).collect();
    let edges = edge_lats.flat_map(|lat| edge_lons.iter().map(move |lon| (lat, *lon)));
    let grid = grid_lats.flat_map(|lat| grid_lons.iter().map(move |lon| (lat, *lon)));
    for (lat, lon) in edges.chain(grid).filter(|(lat, _)| lat.abs() <= 90.0) {
        let expected: &[usize] = if (-80.0..84.0).contains(&lat) {
            &[11, 13, 15]
        } else {
            &[13]
        };
        let lengths: Vec<usize> = values(lat, lon).iter().skip(3).map(String::len).collect();
        assert_eq!(lengths, expected, "{lat} {lon}");
    }
}

/// Metres between two positions, over a sphere, which is close enough at the size of a square.
fn metres(a: (f64, f64), b: (f64, f64)) -> f64 {
    Sphere::EARTH.distance_m(LatLon::new(a.0, a.1), LatLon::new(b.0, b.1))
}

#[test]
fn a_grid_reference_is_read_as_the_middle_of_its_square() {
    // Zones and bands have their edges here, and a square can lie across one.
    let lats = (-80..=80)
        .step_by(8)
        .chain([-90, 84, 90])
        .flat_map(|edge| [-3.3, -1e-4, 0.0, 1e-4, 2.7].map(|offset| f64::from(edge) + offset))
        .filter(|lat| lat.abs() <= 90.0);
    let lons: Vec<f64> = (-180..180)
        .step_by(3)
        .flat_map(|edge| [-1e-4, 0.0, 1e-4, 1.3].map(|offset| f64::from(edge) + offset))
        .collect();
    for (lat, lon) in lats.flat_map(|lat| lons.iter().map(move |lon| (lat, *lon))) {
        for text in values(lat, lon).iter().skip(3) {
            let digits = text.bytes().rev().take_while(u8::is_ascii_digit).count();
            let square_m = 10_f64.powi(5 - i32::try_from(digits / 2).expect("few digits"));
            let read = parse_mgrs(text).unwrap_or_else(|| panic!("reads {text}"));
            // Half a diagonal, with room for the scale of the grid and the shape of the Earth.
            let off = metres(read, (lat, lon));
            assert!(off < square_m * 0.72, "{text}: {off} m from {lat} {lon}");
        }
    }
}

#[test]
fn a_grid_reference_may_have_spaces_and_a_zone_of_one_digit() {
    let written = parse_mgrs("13TDE5595174832");
    assert!(written.is_some());
    assert_eq!(parse_mgrs(" 13t de 55951 74832 "), written);
    assert_eq!(parse_mgrs("4QFJ123678"), parse_mgrs("04QFJ123678"));
    assert!(parse_mgrs("4QFJ123678").is_some());
}

#[test]
fn a_short_polar_reference_is_read_only_with_its_letters_apart() {
    for (joined, apart) in [
        ("BAL180020", "B AL 180 020"),
        ("BAL12180020", "b al 1218 0020"),
        ("ZAH00010001", "Z AH 00010001"),
    ] {
        assert_eq!(parse_mgrs(joined), None, "{joined}");
        let (lat, _) = parse_mgrs(apart).unwrap_or_else(|| panic!("reads {apart}"));
        assert!(lat.abs() > 80.0, "{apart}: {lat}");
    }
    // Radials are written with spaces as well, and AL is a navaid of its own.
    for radial in ["BAL 180 020", "BAL180 020", "B AL180020", "BA L 180 020"] {
        assert_eq!(parse_mgrs(radial), None, "{radial}");
    }
    assert!(parse_mgrs("BAL1218020020").is_some());
    assert_eq!(parse_mgrs("BAL 12180 20020"), parse_mgrs("BAL1218020020"));
}

#[test]
fn text_that_is_no_whole_grid_reference_is_not_read() {
    for text in [
        "",
        "13",
        "13T",
        "13TDE",
        "13TDE5",
        "13TDE55",
        "13TDE5574",
        "13TDE55974",
        "13TDE559512748321",
        "13TDE55951274832112345678901234567890",
        "0TDE559748",
        "61TDE559748",
        "113TDE559748",
        "13IDE559748",
        "13TIE559748",
        "13TDE55974X",
        "13T\u{b0}E559748",
        "YXL",
        "YXL614811",
        "CXL6143448110",
    ] {
        assert_eq!(parse_mgrs(text), None, "{text}");
    }
}
