//! Outlines of airspace and weather as they are seen from the side.
//!
//! Everything known about one airspace, its shelves and its parts beside the path, is laid over
//! each other and drawn as a single stepped shape. Nothing in a shape is below the ground.

use serde::{Deserialize, Serialize};

use crate::profile::{GroundUnder, ProfilePoint, TerrainSample};

/// Shapes thinner than this are not drawn.
const LEAST_HEIGHT_FT: f64 = 1.0;
/// Points closer together than this are one point.
const SAME_NM: f64 = 1e-6;
/// Two stretches with less than this between them are one shape. Boundaries are only found to
/// about 50 ft, which must not show as a gap.
const JOIN_NM: f64 = 0.05;

/// Ground along the route.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    terrain: &'a [TerrainSample],
    unknown_ft: f64,
}

impl<'a> Ground<'a> {
    /// `unknown_ft` stands for the ground where no elevation is loaded, the higher of the two
    /// airports.
    #[must_use]
    pub const fn new(terrain: &'a [TerrainSample], unknown_ft: f64) -> Self {
        Self {
            terrain,
            unknown_ft,
        }
    }

    /// Elevation in feet MSL at a distance from departure.
    #[must_use]
    pub fn elevation_ft(&self, distance_nm: f64, under: GroundUnder) -> f64 {
        let after = self
            .terrain
            .partition_point(|sample| sample.distance_nm < distance_nm);
        let before = after.checked_sub(1).and_then(|at| self.terrain.get(at));
        match (before, self.terrain.get(after)) {
            (Some(low), Some(high)) => {
                let part = (distance_nm - low.distance_nm) / (high.distance_nm - low.distance_nm);
                low.under(under) + (high.under(under) - low.under(under)) * part
            }
            (Some(only), None) | (None, Some(only)) => only.under(under),
            (None, None) => self.unknown_ft,
        }
    }

    /// Ends of a stretch and every point between them where the slope of the ground changes.
    pub fn stops(&self, start_nm: f64, end_nm: f64) -> impl Iterator<Item = f64> + '_ {
        let first = self
            .terrain
            .partition_point(|sample| sample.distance_nm <= start_nm);
        let between = self
            .terrain
            .iter()
            .skip(first)
            .map(|sample| sample.distance_nm)
            .take_while(move |&nm| nm < end_nm);
        std::iter::once(start_nm)
            .chain(between)
            .chain(std::iter::once(end_nm))
    }
}

/// Limits at one distance from departure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// Distance from departure in nautical miles.
    pub distance_nm: f64,
    /// Floor in feet MSL.
    pub floor_ft: f64,
    /// Ceiling in feet MSL.
    pub ceiling_ft: f64,
}

/// One layer between two distances, straight between its stops.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slab {
    stops: Vec<Stop>,
}

impl Slab {
    /// Takes the limits in order of distance and lifts them out of the ground under the path.
    #[must_use]
    pub fn above_ground(limits: impl IntoIterator<Item = Stop>, ground: &Ground<'_>) -> Self {
        let mut stops: Vec<Stop> = Vec::new();
        let mut previous: Option<(Stop, f64)> = None;
        for limit in limits {
            let elevation_ft = ground.elevation_ft(limit.distance_nm, GroundUnder::Path);
            if let Some(before) = previous {
                stops.extend(surfacing(before, (limit, elevation_ft)));
            }
            stops.push(lifted(limit, elevation_ft));
            previous = Some((limit, elevation_ft));
        }
        Self { stops }
    }

    fn at(&self, distance_nm: f64) -> Option<Stop> {
        let after = self
            .stops
            .partition_point(|stop| stop.distance_nm < distance_nm);
        let high = self.stops.get(after)?;
        let Some(low) = after.checked_sub(1).and_then(|at| self.stops.get(at)) else {
            return Some(*high);
        };
        let part = (distance_nm - low.distance_nm) / (high.distance_nm - low.distance_nm);
        Some(Stop {
            distance_nm,
            floor_ft: low.floor_ft + (high.floor_ft - low.floor_ft) * part,
            ceiling_ft: low.ceiling_ft + (high.ceiling_ft - low.ceiling_ft) * part,
        })
    }

    fn covers(&self, start_nm: f64, end_nm: f64) -> bool {
        self.stops
            .first()
            .zip(self.stops.last())
            .is_some_and(|(first, last)| {
                first.distance_nm <= start_nm + SAME_NM && last.distance_nm >= end_nm - SAME_NM
            })
    }
}

fn lifted(limit: Stop, elevation_ft: f64) -> Stop {
    let floor_ft = limit.floor_ft.max(elevation_ft);
    Stop {
        floor_ft,
        ceiling_ft: limit.ceiling_ft.max(floor_ft),
        ..limit
    }
}

/// Where the floor and the ceiling come out of the ground or go into it between two stops.
fn surfacing(
    (from, from_ground_ft): (Stop, f64),
    (to, to_ground_ft): (Stop, f64),
) -> impl Iterator<Item = Stop> {
    let crossing = |from_ft: f64, to_ft: f64| {
        let (above, below) = (from_ft - from_ground_ft, to_ft - to_ground_ft);
        (above * below < 0.0).then_some(above / (above - below))
    };
    let mut parts = [
        crossing(from.floor_ft, to.floor_ft),
        crossing(from.ceiling_ft, to.ceiling_ft),
    ];
    parts.sort_by(|a, b| a.unwrap_or(1.0).total_cmp(&b.unwrap_or(1.0)));
    parts.into_iter().flatten().map(move |part| {
        let between = |from: f64, to: f64| from + (to - from) * part;
        lifted(
            Stop {
                distance_nm: between(from.distance_nm, to.distance_nm),
                floor_ft: between(from.floor_ft, to.floor_ft),
                ceiling_ft: between(from.ceiling_ft, to.ceiling_ft),
            },
            between(from_ground_ft, to_ground_ft),
        )
    })
}

/// One closed shape: along the ceiling and back along the floor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outline {
    /// Upper edge in order of distance.
    pub ceiling: Vec<ProfilePoint>,
    /// Lower edge in order of distance.
    pub floor: Vec<ProfilePoint>,
}

impl Outline {
    fn add(&mut self, stop: Stop) {
        push(&mut self.ceiling, stop.distance_nm, stop.ceiling_ft);
        push(&mut self.floor, stop.distance_nm, stop.floor_ft);
    }

    fn end_nm(&self) -> Option<f64> {
        self.ceiling.last().map(|point| point.distance_nm)
    }
}

/// Adds a point to an edge and drops the one before it when it lies on the line between its
/// neighbours.
fn push(edge: &mut Vec<ProfilePoint>, distance_nm: f64, altitude_ft: f64) {
    let point = ProfilePoint {
        distance_nm,
        altitude_ft,
    };
    if let [.., a, b] = edge.as_slice() {
        let is_level = (a.altitude_ft - b.altitude_ft).abs() < LEAST_HEIGHT_FT
            && (b.altitude_ft - altitude_ft).abs() < LEAST_HEIGHT_FT;
        let is_step = (a.distance_nm - distance_nm).abs() < SAME_NM;
        if is_level || is_step {
            edge.pop();
        }
    }
    if edge.last() != Some(&point) {
        edge.push(point);
    }
}

/// The same thing seen on the path and over the whole corridor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Silhouette {
    /// What is directly over and under the path.
    pub on_path: Vec<Outline>,
    /// Everything within the corridor, empty when that adds nothing to what is on the path.
    pub in_corridor: Vec<Outline>,
}

impl Silhouette {
    /// Draws slabs that were found at an offset from the path in nautical miles.
    #[must_use]
    pub fn new(slabs: &[(f64, Slab)]) -> Self {
        let all = |is_wanted: fn(f64) -> bool| -> Vec<Slab> {
            slabs
                .iter()
                .filter(|(offset_nm, _)| is_wanted(*offset_nm))
                .map(|(_, slab)| slab.clone())
                .collect()
        };
        let on_path = outlines(&all(|offset_nm| offset_nm == 0.0));
        let mut in_corridor = outlines(&all(|_| true));
        if in_corridor == on_path {
            in_corridor.clear();
        }
        Self {
            on_path,
            in_corridor,
        }
    }
}

/// Lays slabs over each other: at every distance from the lowest floor to the highest ceiling.
#[must_use]
pub fn outlines(slabs: &[Slab]) -> Vec<Outline> {
    let mut stops: Vec<f64> = slabs
        .iter()
        .flat_map(|slab| &slab.stops)
        .map(|stop| stop.distance_nm)
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < SAME_NM);
    let mut shapes: Vec<Outline> = Vec::new();
    for pair in stops.windows(2) {
        let &[start_nm, end_nm] = pair else { continue };
        let Some((start, end)) = over(slabs, start_nm, end_nm) else {
            continue;
        };
        let joins = shapes
            .last()
            .and_then(Outline::end_nm)
            .is_some_and(|last_nm| start_nm - last_nm < JOIN_NM);
        if !joins {
            shapes.push(Outline::default());
        }
        if let Some(shape) = shapes.last_mut() {
            shape.add(start);
            shape.add(end);
        }
    }
    shapes
}

/// Limits of everything between two neighbouring stops, at both of them.
fn over(slabs: &[Slab], start_nm: f64, end_nm: f64) -> Option<(Stop, Stop)> {
    let joined = |a: Stop, b: Stop| Stop {
        floor_ft: a.floor_ft.min(b.floor_ft),
        ceiling_ft: a.ceiling_ft.max(b.ceiling_ft),
        ..a
    };
    slabs
        .iter()
        .filter(|slab| slab.covers(start_nm, end_nm))
        .filter_map(|slab| slab.at(start_nm).zip(slab.at(end_nm)))
        .filter(|ends| {
            [ends.0, ends.1]
                .iter()
                .any(|stop| stop.ceiling_ft - stop.floor_ft >= LEAST_HEIGHT_FT)
        })
        .reduce(|a, b| (joined(a.0, b.0), joined(a.1, b.1)))
}

#[cfg(test)]
mod tests;
