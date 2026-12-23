//! The marker beacon receiver.

use sim_geo::{Geodetic, egm96_undulation_m};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon, METRES_PER_NM};

const TABLE: &str = include_str!("../data/markers.txt");
/// A beacon is not heard from higher above it than this, feet.
const HIGHEST_FT: f64 = 3_000.0;
/// Further off in latitude than this no beacon is heard, degrees.
const NEAR_DEG: f64 = 0.05;
/// The beam is this much wider across the approach than along it.
const ACROSS: f64 = 2.0;
/// How much further the beam is heard with the receiver on high sensitivity.
const HIGH: f64 = 2.0;

/// Half the length of approach over which each kind of beacon is heard, metres: outer,
/// middle and inner, as the coverage that the international standard asks of them.
const HALF_LENGTH_M: [f64; 3] = [300.0, 150.0, 75.0];

/// A beacon whose beam stands upright on an approach.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Beacon {
    /// 0 outer, 1 middle, 2 inner.
    kind: u8,
    at: LatLon,
    elevation_ft: f64,
    /// True course of the approach, degrees.
    course_deg: f64,
}

impl Beacon {
    fn read(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let kind = match words.next()? {
            "OM" => 0,
            "MM" => 1,
            "IM" => 2,
            _ => return None,
        };
        let mut number = || words.next()?.parse::<f64>().ok();
        Some(Self {
            kind,
            at: LatLon::new(number()?, number()?),
            elevation_ft: number()?,
            course_deg: number()?,
        })
    }

    fn reaches(&self, at: LatLon, altitude_ft: f64, sensitivity: f64) -> bool {
        if !(0.0..HIGHEST_FT).contains(&(altitude_ft - self.elevation_ft)) {
            return false;
        }
        // Most beacons are nowhere near.
        if (at.lat_deg - self.at.lat_deg).abs() > NEAR_DEG {
            return false;
        }
        let half = HALF_LENGTH_M.get(usize::from(self.kind));
        let half_nm = half.copied().unwrap_or_default() * sensitivity / METRES_PER_NM;
        let place = at.about(self.at, self.course_deg);
        (place.along_nm / half_nm).hypot(place.across_nm / (half_nm * ACROSS)) <= 1.0
    }
}

/// The receiver, with the beacons there are.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkerReceiver {
    beacons: Vec<Beacon>,
}

impl Default for MarkerReceiver {
    fn default() -> Self {
        Self {
            beacons: TABLE.lines().filter_map(Beacon::read).collect(),
        }
    }
}

impl MarkerReceiver {
    /// The beacon heard at `antenna`: 0 outer, 1 middle, 2 inner. `high` is the receiver's
    /// sensitivity.
    pub(crate) fn receive(&self, antenna: Geodetic, high: bool) -> Option<u8> {
        let geoid_m = egm96_undulation_m(antenna.lat_rad, antenna.lon_rad);
        let altitude_ft = (antenna.height_m - geoid_m) * FEET_PER_METRE;
        let at = LatLon::new(antenna.lat_rad.to_degrees(), antenna.lon_rad.to_degrees());
        let sensitivity = if high { HIGH } else { 1.0 };
        let heard = |beacon: &&Beacon| beacon.reaches(at, altitude_ft, sensitivity);
        self.beacons.iter().find(heard).map(|beacon| beacon.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outer marker of runway 1 at Wilmington, and its approach.
    const OUTER: LatLon = LatLon::new(39.581_21, -75.613_89);
    const APPROACH_DEG: f64 = 5.0;

    fn heard(at: LatLon, altitude_ft: f64, high: bool) -> Option<u8> {
        let geoid_m = egm96_undulation_m(at.lat_deg.to_radians(), at.lon_deg.to_radians());
        let height_m = altitude_ft / FEET_PER_METRE + geoid_m;
        let antenna = Geodetic::from_degrees(at.lat_deg, at.lon_deg, height_m);
        MarkerReceiver::default().receive(antenna, high)
    }

    #[test]
    fn every_line_of_the_table_is_a_beacon() {
        let lines = TABLE.lines().filter(|line| !line.starts_with('#')).count();
        let beacons = MarkerReceiver::default().beacons;
        assert!(lines > 300);
        assert_eq!(beacons.len(), lines);
        assert!((0..3).all(|kind| beacons.iter().any(|beacon| beacon.kind == kind)));
    }

    #[test]
    fn a_marker_is_heard_over_it_only() {
        assert_eq!(heard(OUTER, 1_600.0, false), Some(0));
        assert_eq!(heard(OUTER, 6_000.0, false), None, "too high");
        let before = OUTER.moved(APPROACH_DEG + 180.0, 0.25);
        assert_eq!(heard(before, 1_600.0, false), None);
        assert_eq!(heard(before, 1_600.0, true), Some(0), "earlier on high");
        let beside = OUTER.moved(APPROACH_DEG + 90.0, 0.25);
        assert_eq!(heard(beside, 1_600.0, false), Some(0), "wider across");
        assert_eq!(heard(OUTER.moved(0.0, 3.0), 1_600.0, true), None);
    }

    #[test]
    fn a_marker_sounds_for_as_long_as_the_standard_asks() {
        let steps = (-400..=400).map(|index| f64::from(index) * 2.0 / METRES_PER_NM);
        let long = steps
            .filter(|nm| heard(OUTER.moved(APPROACH_DEG, *nm), 1_600.0, false).is_some())
            .count() as f64
            * 2.0;
        assert!((400.0..=800.0).contains(&long), "{long} m");
    }
}
