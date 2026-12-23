//! What the view through the windscreen shows of the ground: towers, and the net of
//! meridians and parallels that lies over the terrain.

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, Obstacle};
use sim3x_avionics::sensed::GpsFix;

/// Seconds what is seen holds.
const HOLD_S: f64 = 1.0;
/// Farthest a tower is looked for, nautical miles.
const TOWERS_NM: f64 = 8.0;
/// Most towers seen at once, the nearest.
const TOWERS: usize = 40;
/// Least height of a tower above the ground, feet.
const TOWER_FT: f64 = 200.0;
/// A tower this far below the aircraft is no longer shown, feet.
const BELOW_FT: f64 = 1_000.0;
/// Knots of the net in an arc minute.
const PER_MINUTE: i32 = 2;
/// Knots on each side of the net's middle.
const HALF: i32 = 13;
/// Knots along a side.
pub(crate) const KNOTS: usize = 2 * HALF as usize + 1;
/// Places looked at along a sight line to tell whether the ground hides its end.
const LOOKS: u8 = 8;

/// A knot of the net: a place on the ground.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Knot {
    pub(crate) at: LatLon,
    /// Height of the ground above mean sea level, feet.
    pub(crate) ground_ft: f64,
    /// The aircraft sees it.
    pub(crate) seen: bool,
}

/// What is ahead on the ground.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ahead {
    at_s: Option<f64>,
    /// The towers the aircraft sees, the nearest first.
    pub(crate) towers: Vec<Obstacle>,
    /// Latitude and longitude of the net's middle, half arc minutes.
    middle: Option<[i32; 2]>,
    /// The net by rows from the south-west; empty where the terrain is not known.
    pub(crate) net: Vec<Knot>,
}

/// Whether the ground between `eye`, `eye_ft` high, and `to` hides what is `to_ft` high.
fn hidden(
    eye: LatLon,
    eye_ft: f64,
    to: LatLon,
    to_ft: f64,
    ground: &impl Fn(LatLon) -> Option<f64>,
) -> bool {
    let (nm, course) = (eye.distance_nm(to), eye.course_deg(to));
    (1..LOOKS).any(|look| {
        let share = f64::from(look) / f64::from(LOOKS);
        let sight_ft = eye_ft + (to_ft - eye_ft) * share;
        // The Earth bulges between two places by the product of their distances.
        let bulge_ft = 0.883 * nm * nm * share * (1.0 - share);
        ground(eye.moved(course, nm * share)).is_some_and(|ft| ft + bulge_ft > sight_ft)
    })
}

/// The place in the net, from its south-west `corner`, of the knot nearest to `at`.
fn place(corner: LatLon, at: LatLon) -> Option<usize> {
    let cell = |deg: f64| {
        let knots = (deg * 60.0 * f64::from(PER_MINUTE)).round();
        (0.0..KNOTS as f64)
            .contains(&knots)
            .then_some(knots as usize)
    };
    let row = cell(at.lat_deg - corner.lat_deg)?;
    Some(row * KNOTS + cell(at.lon_deg - corner.lon_deg)?)
}

impl Ahead {
    /// Looks out again when what was seen no longer holds.
    pub(super) fn refresh(&mut self, fix: &GpsFix, db: &dyn NavDb, now_s: f64) {
        if self.at_s.is_some_and(|at| now_s - at < HOLD_S) {
            return;
        }
        self.at_s = Some(now_s);
        let (here, high) = (fix.at, fix.altitude_ft);
        let mut towers = db.obstacles(here, TOWERS_NM);
        let near = |tower: &Obstacle| here.distance_nm(tower.at);
        let terrain = |at| db.terrain_ft(at);
        towers.retain(|tower| {
            tower.height_ft >= TOWER_FT
                && tower.top_msl_ft > high - BELOW_FT
                && near(tower) < TOWERS_NM
                && !hidden(here, high, tower.at, tower.top_msl_ft, &terrain)
        });
        towers.sort_by(|a, b| near(a).total_cmp(&near(b)));
        towers.truncate(TOWERS);
        self.towers = towers;
        self.spread(fix, db);
    }

    /// Lays the net where the aircraft is and marks what of it is seen.
    fn spread(&mut self, fix: &GpsFix, db: &dyn NavDb) {
        let half_minutes = |deg: f64| (deg * 60.0 * f64::from(PER_MINUTE)).round() as i32;
        let middle = [fix.at.lat_deg, fix.at.lon_deg].map(half_minutes);
        // Whole minutes lie on even knots.
        let middle = middle.map(|at| at - at.rem_euclid(PER_MINUTE));
        if self.middle != Some(middle) {
            self.middle = Some(middle);
            let [lat, lon] = middle;
            let deg = |at: i32| f64::from(at) / 60.0 / f64::from(PER_MINUTE);
            let knots = (-HALF..=HALF).flat_map(|row| {
                (-HALF..=HALF).map(move |column| LatLon::new(deg(lat + row), deg(lon + column)))
            });
            let net: Option<Vec<Knot>> = knots
                .map(|at| {
                    let ground_ft = db.terrain_ft(at)?;
                    Some(Knot {
                        at,
                        ground_ft,
                        seen: true,
                    })
                })
                .collect();
            self.net = net.unwrap_or_default();
        }
        let heights: Vec<f64> = self.net.iter().map(|knot| knot.ground_ft).collect();
        let corner = self.net.first().map(|knot| knot.at).unwrap_or_default();
        let ground = |at: LatLon| heights.get(place(corner, at)?).copied();
        for knot in &mut self.net {
            // The knot nearest the sight line's end is the end itself.
            let high = knot.ground_ft + 60.0;
            knot.seen = !hidden(fix.at, fix.altitude_ft, knot.at, high, &ground);
        }
    }

    /// Height of the ground at the knot nearest to `at`, feet.
    pub(crate) fn ground_ft(&self, at: LatLon) -> Option<f64> {
        let corner = self.net.first()?.at;
        let knot = place(corner, at)?;
        self.net.get(knot).map(|knot| knot.ground_ft)
    }

    /// The lines of the net, each a row of knots: the parallels, then the meridians.
    pub(crate) fn lines(&self) -> impl Iterator<Item = impl Iterator<Item = &Knot>> {
        let whole = 1..KNOTS;
        let line =
            |first: usize, step: usize| self.net.iter().skip(first).step_by(step).take(KNOTS);
        // Every second knot of a side lies on a whole minute.
        let along = whole
            .clone()
            .step_by(2)
            .map(move |row| line(row * KNOTS, 1));
        let up = whole.step_by(2).map(move |column| line(column, KNOTS));
        along.chain(up)
    }
}
