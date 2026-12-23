//! How a position is written: in degrees or on a grid, on the datum the pilot chose.

#[cfg(test)]
mod tests;

use std::f64::consts::FRAC_PI_4;

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::suite::settings::{LocationFormat, MapDatum, PositionSetup};

/// Scale of the transverse projection along its middle meridian, and of the polar one at
/// its pole.
const GRID_SCALE: f64 = 0.999_6;
const POLAR_SCALE: f64 = 0.994;
/// What the poles are moved by on the polar grid, metres.
const POLAR_FALSE_M: f64 = 2_000_000.0;
/// Bands of latitude of the transverse grid, eight degrees each from 80 degrees south.
const BANDS: &str = "CDEFGHJKLMNPQRSTUVWXX";

/// An ellipsoid: its equatorial radius, metres, and how many times its flattening goes
/// into one.
#[derive(Debug, Clone, Copy)]
struct Ellipsoid {
    radius_m: f64,
    inverse_flattening: f64,
}

const WGS84: Ellipsoid = ellipsoid(6_378_137.0, 298.257_223_563);

const fn ellipsoid(radius_m: f64, inverse_flattening: f64) -> Ellipsoid {
    Ellipsoid {
        radius_m,
        inverse_flattening,
    }
}

impl Ellipsoid {
    /// The square of its eccentricity.
    fn squeeze(self) -> f64 {
        (2.0 - 1.0 / self.inverse_flattening) / self.inverse_flattening
    }

    /// From the centre of the earth to a point on it, metres.
    fn centred(self, at: LatLon) -> [f64; 3] {
        let (sin, cos) = at.lat_deg.to_radians().sin_cos();
        let (east, north) = at.lon_deg.to_radians().sin_cos();
        let squeeze = self.squeeze();
        let normal = self.radius_m / (1.0 - squeeze * sin * sin).sqrt();
        let axis = normal * cos;
        [axis * north, axis * east, normal * (1.0 - squeeze) * sin]
    }

    /// The point on it beneath a place near it.
    fn beneath(self, [x, y, z]: [f64; 3]) -> LatLon {
        let squeeze = self.squeeze();
        let axis = x.hypot(y);
        let mut lat = z.atan2(axis * (1.0 - squeeze));
        // Every round gains more than two figures, and the first is good to a few metres.
        for _ in 0..5 {
            let sin = lat.sin();
            let normal = self.radius_m / (1.0 - squeeze * sin * sin).sqrt();
            lat = (z + squeeze * normal * sin).atan2(axis);
        }
        LatLon::new(lat.to_degrees(), y.atan2(x).to_degrees())
    }
}

/// A datum's ellipsoid and where its centre lies from that of WGS 84, metres: the mean
/// shifts of NIMA's Technical Report 8350.2.
const fn shape(datum: MapDatum) -> (Ellipsoid, [f64; 3]) {
    match datum {
        MapDatum::Wgs84 => (WGS84, [0.0; 3]),
        MapDatum::Nad83 => (ellipsoid(6_378_137.0, 298.257_222_101), [0.0; 3]),
        MapDatum::Nad27 => (ellipsoid(6_378_206.4, 294.978_698_2), [-8.0, 160.0, 176.0]),
        MapDatum::European1950 => (ellipsoid(6_378_388.0, 297.0), [-87.0, -98.0, -121.0]),
        MapDatum::Osgb36 => (
            ellipsoid(6_377_563.396, 299.324_964_6),
            [375.0, -111.0, 431.0],
        ),
        MapDatum::Tokyo => (
            ellipsoid(6_377_397.155, 299.152_812_8),
            [-148.0, 507.0, 685.0],
        ),
    }
}

/// `at` on `datum`, and the ellipsoid it is on.
fn on_datum(at: LatLon, datum: MapDatum) -> (LatLon, Ellipsoid) {
    let (ellipsoid, [dx, dy, dz]) = shape(datum);
    if datum == MapDatum::Wgs84 {
        return (at, ellipsoid);
    }
    let [x, y, z] = WGS84.centred(at);
    (ellipsoid.beneath([x - dx, y - dy, z - dz]), ellipsoid)
}

/// A position as the pilot has set positions up: its latitude and its longitude, or its
/// zone with the easting, and its northing.
pub(crate) fn written(at: LatLon, setup: PositionSetup) -> [String; 2] {
    let (at, ellipsoid) = on_datum(at, setup.datum);
    if setup.format == LocationFormat::Grid {
        return grid(at, ellipsoid);
    }
    let angle = |deg: f64, [plus, minus]: [char; 2], figures: usize| {
        let letter = if deg < 0.0 { minus } else { plus };
        format!("{letter}{}", angle(deg.abs(), setup.format, figures))
    };
    [
        angle(at.lat_deg, ['N', 'S'], 2),
        angle(at.lon_deg, ['E', 'W'], 3),
    ]
}

/// An angle, its whole degrees in at least so many figures.
fn angle(deg: f64, format: LocationFormat, figures: usize) -> String {
    match format {
        LocationFormat::Degrees => format!("{deg:0width$.5}°", width = figures + 6),
        LocationFormat::Seconds => {
            let tenths = (deg * 36_000.0).round();
            let whole = (tenths / 36_000.0).floor();
            let rest = tenths - whole * 36_000.0;
            let minutes = (rest / 600.0).floor();
            let seconds = (rest - minutes * 600.0) / 10.0;
            format!("{whole:0figures$.0}°{minutes:02.0}'{seconds:04.1}\"")
        }
        LocationFormat::Minutes | LocationFormat::Grid => {
            let minutes = (deg * 60_000.0).round() / 1_000.0;
            let whole = (minutes / 60.0).floor();
            let rest = minutes - whole * 60.0;
            format!("{whole:0figures$.0}°{rest:06.3}'")
        }
    }
}

/// The zone and the easting, and the northing: on the transverse grid between 80 degrees
/// south and 84 degrees north, and on the polar one beyond.
fn grid(at: LatLon, ellipsoid: Ellipsoid) -> [String; 2] {
    if !(-80.0..84.0).contains(&at.lat_deg) {
        let north = at.lat_deg > 0.0;
        let letter = match (north, at.lon_deg < 0.0) {
            (true, true) => 'Y',
            (true, false) => 'Z',
            (false, true) => 'A',
            (false, false) => 'B',
        };
        let [east, up] = polar(at, ellipsoid);
        return [format!("{letter} {east:07.0}"), format!("{up:07.0}")];
    }
    let zone = zone(at);
    let band = ((at.lat_deg + 80.0) / 8.0).floor() as usize;
    let band = BANDS.chars().nth(band).unwrap_or('X');
    let [east, north] = transverse(at, f64::from(zone) * 6.0 - 183.0, ellipsoid);
    [
        format!("{zone:02}{band} {east:07.0}"),
        format!("{north:07.0}"),
    ]
}

/// The zone of the transverse grid, with the exceptions about Norway and Svalbard.
fn zone(at: LatLon) -> u8 {
    let (lat, lon) = (at.lat_deg, at.lon_deg);
    if (56.0..64.0).contains(&lat) && (3.0..12.0).contains(&lon) {
        return 32;
    }
    if lat >= 72.0 && (0.0..42.0).contains(&lon) {
        let ends = [(9.0, 31), (21.0, 33), (33.0, 35), (42.0, 37)];
        if let Some((_, zone)) = ends.into_iter().find(|(end, _)| lon < *end) {
            return zone;
        }
    }
    (((lon + 180.0) / 6.0).floor().rem_euclid(60.0) as u8).wrapping_add(1)
}

/// Easting and northing about the meridian `middle_deg`, metres, by Krüger's series.
fn transverse(at: LatLon, middle_deg: f64, ellipsoid: Ellipsoid) -> [f64; 2] {
    let n = 1.0 / (2.0 * ellipsoid.inverse_flattening - 1.0);
    let radius = ellipsoid.radius_m / (1.0 + n) * (1.0 + n * n / 4.0 + n.powi(4) / 64.0);
    let series = [
        n / 2.0 - 2.0 * n * n / 3.0 + 5.0 * n.powi(3) / 16.0,
        13.0 * n * n / 48.0 - 3.0 * n.powi(3) / 5.0,
        61.0 * n.powi(3) / 240.0,
    ];
    let sin = at.lat_deg.to_radians().sin();
    let squeeze = 2.0 * n.sqrt() / (1.0 + n);
    let t = (sin.atanh() - squeeze * (squeeze * sin).atanh()).sinh();
    let (sin_lon, cos_lon) = (at.lon_deg - middle_deg).to_radians().sin_cos();
    let up = t.atan2(cos_lon);
    let across = (sin_lon / (1.0 + t * t).sqrt()).atanh();
    let (mut north, mut east) = (up, across);
    for (index, part) in (1_u8..).zip(series) {
        let twice = 2.0 * f64::from(index);
        north += part * (twice * up).sin() * (twice * across).cosh();
        east += part * (twice * up).cos() * (twice * across).sinh();
    }
    let from = if at.lat_deg < 0.0 { 10_000_000.0 } else { 0.0 };
    [
        500_000.0 + GRID_SCALE * radius * east,
        from + GRID_SCALE * radius * north,
    ]
}

/// Easting and northing on the grid about the nearer pole, metres.
fn polar(at: LatLon, ellipsoid: Ellipsoid) -> [f64; 2] {
    let e = ellipsoid.squeeze().sqrt();
    let lat = at.lat_deg.abs().to_radians();
    let bent = e * lat.sin();
    let t = (FRAC_PI_4 - lat / 2.0).tan() / ((1.0 - bent) / (1.0 + bent)).powf(e / 2.0);
    let size = ((1.0 + e).powf(1.0 + e) * (1.0 - e).powf(1.0 - e)).sqrt();
    let out = 2.0 * ellipsoid.radius_m * POLAR_SCALE * t / size;
    let (sin, cos) = at.lon_deg.to_radians().sin_cos();
    let toward = if at.lat_deg > 0.0 { -1.0 } else { 1.0 };
    [
        POLAR_FALSE_M + out * sin,
        POLAR_FALSE_M + toward * out * cos,
    ]
}
