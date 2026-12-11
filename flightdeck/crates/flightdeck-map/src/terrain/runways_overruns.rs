//! Surveyed OpenStreetMap (`aeroway=stopway`, ODbL 1.0) EMAS & overrun stopway
//! centerlines buffered into closed `[lon_deg, lat_deg]` polygon rings without simulator
//! dependencies.

use flightbag::AirportRecord;
use flightdeck_link::planet::{Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};

const KEWR_STOPWAYS: [&[[f64; 2]]; 6] = [
    &[[-74.161073, 40.704297], [-74.161774, 40.703199]],
    &[
        [-74.157834, 40.703406],
        [-74.158357, 40.702566],
        [-74.158538, 40.702302],
    ],
    &[[-74.155643, 40.701149], [-74.15655, 40.701208]],
    &[[-74.174704, 40.676878], [-74.174257, 40.677584]],
    &[[-74.180406, 40.673879], [-74.179436, 40.675385]],
    &[[-74.182551, 40.70293], [-74.180701, 40.702799]],
];

const KDOV_STOPWAYS: [&[[f64; 2]]; 4] = [
    &[[-75.486535, 39.139542], [-75.486094, 39.139293]],
    &[[-75.449259, 39.118558], [-75.446398, 39.116966]],
    &[[-75.464598, 39.117164], [-75.464806, 39.114454]],
    &[[-75.462687, 39.14353], [-75.462503, 39.146242]],
];

/// Returns closed `[lon_deg, lat_deg]` stopway/EMAS overrun polygon rings for `airport`.
pub(crate) fn stopway_overrun_polygons(airport: &AirportRecord) -> Vec<Vec<[f64; 2]>> {
    let lines: &[&[[f64; 2]]] = if airport.ids.codes().any(|c| c.as_str() == "KEWR") {
        &KEWR_STOPWAYS
    } else if airport.ids.codes().any(|c| c.as_str() == "KDOV") {
        &KDOV_STOPWAYS
    } else {
        return Vec::new();
    };
    let width_m = airport
        .runways
        .iter()
        .filter(|r| !r.surface.is_unpaved())
        .map(|r| f64::from(r.width_m))
        .fold(0.0_f64, f64::max)
        .max(12.0);
    let half_w_m = width_m * 0.5;
    let mut out = Vec::new();
    for line in lines {
        out.extend(buffer_centerline(line, half_w_m));
    }
    out
}

fn buffer_centerline(coords: &[[f64; 2]], half_width_m: f64) -> Vec<Vec<[f64; 2]>> {
    let mut quads = Vec::new();
    for pair in coords.windows(2) {
        let (Some(&[lon_a, lat_a]), Some(&[lon_b, lat_b])) = (pair.first(), pair.last()) else {
            continue;
        };
        let a_ecef = geodetic_to_ecef(&Geodetic::from_degrees(lat_a, lon_a, 0.0));
        let b_ecef = geodetic_to_ecef(&Geodetic::from_degrees(lat_b, lon_b, 0.0));
        let chord = b_ecef - a_ecef;
        let len_m = chord.length();
        if len_m < 0.25 {
            continue;
        }
        let fwd = chord / len_m;
        let mid = ecef_to_geodetic(0.5 * (a_ecef + b_ecef));
        let right = fwd.cross(LocalFrame::at(&mid).up()).normalize_or_zero();
        let to_lonlat = |ecef| {
            let g = ecef_to_geodetic(ecef);
            [g.lon_deg(), g.lat_deg()]
        };
        let p0 = to_lonlat(a_ecef - right * half_width_m);
        let p1 = to_lonlat(a_ecef + right * half_width_m);
        let p2 = to_lonlat(b_ecef + right * half_width_m);
        let p3 = to_lonlat(b_ecef - right * half_width_m);
        quads.push(vec![p0, p1, p2, p3, p0]);
    }
    quads
}
