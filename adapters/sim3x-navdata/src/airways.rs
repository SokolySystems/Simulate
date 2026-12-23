//! Airways, from the first two tables of a procedure pack.
//!
//! `flightdeck-map` reads the same pack, but finds an airway only by its name. Drawing the
//! airways near an aircraft, and listing one end to end, take the tables themselves.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use flightbag_core::AirwayRouteClass;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::AirwayLevel;

use crate::grid::{Bounds, Grid, keep_nearest};

const HEADER_BYTES: usize = 48;
const AIRWAY_BYTES: usize = 16;
const FIX_BYTES: usize = 24;
/// The unit of the altitudes of a pack, feet.
const ALTITUDE_UNIT_FT: f64 = 100.0;

/// A fix of an airway.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AirwayFix {
    pub(crate) ident: String,
    pub(crate) at: LatLon,
    /// The lowest altitude to fly to the next fix at, feet, where one is published.
    pub(crate) minimum_ft: Option<f64>,
}

/// A leg of an airway.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Leg {
    pub(crate) route: String,
    pub(crate) ends: [AirwayFix; 2],
}

/// The legs of the airways of one level, found by where each of their ends is.
#[derive(Debug, Clone, Default)]
struct Legs {
    legs: Vec<Leg>,
    ends: Grid,
}

/// The airways of a pack.
#[derive(Debug, Clone, Default)]
pub(crate) struct Airways {
    /// The stretches of each airway a pilot can fly without a gap.
    routes: BTreeMap<String, Vec<Vec<AirwayFix>>>,
    low: Legs,
    high: Legs,
}

impl Airways {
    /// Reads the airways of an `FBCIFP01` pack, or `None` if they are cut short.
    pub(crate) fn read(pack: &[u8]) -> Option<Self> {
        let airways = u32::from_le_bytes(field(pack, 16)?) as usize;
        let fixes = u32::from_le_bytes(field(pack, 20)?) as usize;
        let first_fix = HEADER_BYTES.checked_add(airways.checked_mul(AIRWAY_BYTES)?)?;
        let mut routes = BTreeMap::new();
        for airway in 0..airways {
            let row = HEADER_BYTES + airway * AIRWAY_BYTES;
            let count = usize::from(u16::from_le_bytes(field(pack, row + 10)?));
            let start = u32::from_le_bytes(field(pack, row + 12)?) as usize;
            if start.checked_add(count)? > fixes {
                return None;
            }
            let stretches = read_stretches(pack, first_fix + start * FIX_BYTES, count)?;
            routes.insert(ident(pack, row)?, stretches);
        }
        Some(Self {
            low: Legs::of(&routes, AirwayLevel::Low),
            high: Legs::of(&routes, AirwayLevel::High),
            routes,
        })
    }

    /// The stretch of `route` that passes `through`.
    pub(crate) fn through(&self, route: &str, through: &str) -> &[AirwayFix] {
        self.stretches(route)
            .find(|stretch| stretch.iter().any(|fix| fix.ident == through))
            .unwrap_or_default()
    }

    /// The fixes of `route` from `from` to `to`, whichever way that runs.
    pub(crate) fn between(&self, route: &str, from: &str, to: &str) -> Vec<AirwayFix> {
        self.stretches(route)
            .find_map(|stretch| {
                let from = stretch.iter().position(|fix| fix.ident == from)?;
                let to = stretch.iter().position(|fix| fix.ident == to)?;
                let mut fixes = stretch.get(from.min(to)..=from.max(to))?.to_vec();
                if to < from {
                    fixes.reverse();
                }
                Some(fixes)
            })
            .unwrap_or_default()
    }

    /// Up to `limit` legs of airways of `level` with an end within `radius_nm` of `near`,
    /// the nearest first.
    pub(crate) fn legs_near(
        &self,
        near: LatLon,
        radius_nm: f64,
        level: AirwayLevel,
        limit: usize,
    ) -> Vec<Leg> {
        let legs = match level {
            AirwayLevel::Low => &self.low,
            AirwayLevel::High => &self.high,
        };
        legs.near(near, radius_nm, limit)
    }

    fn stretches(&self, route: &str) -> impl Iterator<Item = &[AirwayFix]> {
        self.routes
            .get(route)
            .into_iter()
            .flatten()
            .map(Vec::as_slice)
    }
}

/// The part of the sky the airway `route` is in, unless it is neither for low nor for high
/// flight.
fn level(route: &str) -> Option<AirwayLevel> {
    match AirwayRouteClass::from_route_ident(route) {
        AirwayRouteClass::Victor | AirwayRouteClass::Tango => Some(AirwayLevel::Low),
        AirwayRouteClass::Jet | AirwayRouteClass::Quebec => Some(AirwayLevel::High),
        _ => None,
    }
}

impl Legs {
    fn of(routes: &BTreeMap<String, Vec<Vec<AirwayFix>>>, wanted: AirwayLevel) -> Self {
        let of_level = routes
            .iter()
            .filter(|(route, _)| level(route) == Some(wanted));
        let legs: Vec<Leg> = of_level
            .flat_map(|(route, stretches)| {
                let pairs = stretches.iter().flat_map(|stretch| stretch.windows(2));
                pairs.filter_map(|pair| {
                    Some(Leg {
                        route: route.clone(),
                        ends: pair.to_vec().try_into().ok()?,
                    })
                })
            })
            .collect();
        let ends = (0_u32..).zip(&legs);
        Self {
            ends: Grid::new(
                ends.flat_map(|(item, leg)| leg.ends.each_ref().map(|end| (item, end.at))),
            ),
            legs,
        }
    }

    fn near(&self, near: LatLon, radius_nm: f64, limit: usize) -> Vec<Leg> {
        let distance = |leg: &Leg| {
            let [a, b] = leg.ends.each_ref().map(|end| end.at.distance_nm(near));
            a.min(b)
        };
        let mut items: Vec<u32> = self.ends.about(&Bounds::around(near, radius_nm)).collect();
        items.sort_unstable();
        items.dedup();
        let mut found: Vec<(f64, u32)> = items
            .into_iter()
            .filter_map(|item| Some((distance(self.legs.get(item as usize)?), item)))
            .filter(|(distance, _)| *distance <= radius_nm)
            .collect();
        keep_nearest(&mut found, limit);
        found
            .iter()
            .filter_map(|(_, item)| self.legs.get(*item as usize).cloned())
            .collect()
    }
}

/// Reads `count` fixes at `offset`, parted where the airway has a gap.
fn read_stretches(pack: &[u8], offset: usize, count: usize) -> Option<Vec<Vec<AirwayFix>>> {
    let mut stretches = Vec::new();
    let mut stretch = Vec::new();
    for fix in 0..count {
        let row = offset + fix * FIX_BYTES;
        let degrees = |at| Some(f64::from(i32::from_le_bytes(field(pack, at)?)) / 1e6);
        let [gap_after] = field(pack, row + 11)?;
        let minimum = u16::from_le_bytes(field(pack, row + 20)?);
        stretch.push(AirwayFix {
            ident: ident(pack, row)?,
            at: LatLon::new(degrees(row + 12)?, degrees(row + 16)?),
            minimum_ft: (minimum > 0).then(|| f64::from(minimum) * ALTITUDE_UNIT_FT),
        });
        if gap_after != 0 {
            stretches.push(std::mem::take(&mut stretch));
        }
    }
    stretches.push(stretch);
    stretches.retain(|stretch| !stretch.is_empty());
    Some(stretches)
}

fn ident(pack: &[u8], offset: usize) -> Option<String> {
    let padded: [u8; 8] = field(pack, offset)?;
    let ident = std::str::from_utf8(&padded).ok()?;
    Some(ident.trim_end_matches(['\0', ' ']).to_owned())
}

fn field<const N: usize>(pack: &[u8], offset: usize) -> Option<[u8; N]> {
    pack.get(offset..)?.first_chunk().copied()
}
