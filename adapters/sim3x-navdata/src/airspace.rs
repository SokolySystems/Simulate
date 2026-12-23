//! Controlled and special use airspace, from a compiled FAA airspace archive.
//!
//! The archive is a pyramid of map tiles, made to be drawn a few tiles at a time. An alert
//! asks another question, whether an aircraft is in a volume, and needs whole outlines. So
//! one level of the pyramid is read in full, once, and its clipped pieces are joined.

mod archive;
mod frequencies;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use flightbag_core::{
    AirspaceClassification, AltitudeDatum, ControlledAirspaceClass, SuaKind, VerticalLimit,
};
use flightdeck_map::airspace::pmtiles::{DecodedAirspaceFeature, decode_mvt_airspace_features};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{AirportFrequency, Airspace, AirspaceClass};
use world_core::GeodeticPosition;

use crate::error::NavDataError;
use crate::grid::Bounds;
use archive::Archive;

/// The level read. Every level from 6 has all the volumes kept; on this one an outline is
/// true to about 80 metres, and the archive still reads in a fraction of a second.
const ZOOM: u8 = 7;
/// Above every aircraft: the ceiling of airspace that has none.
const NO_CEILING_FT: f64 = 100_000.0;
/// Pieces smaller than this are crumbs of joining, not airspace, square nautical miles.
const CRUMB_NM2: f64 = 0.02;

/// A height as it is published.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Limit {
    /// Feet above mean sea level.
    Msl(f64),
    /// Feet above the ground.
    Agl(f64),
}

impl Limit {
    fn msl_ft(self, ground_ft: impl FnOnce() -> f64) -> f64 {
        match self {
            Self::Msl(feet) => feet,
            // The surface itself is written as zero, whatever the ground's height: nothing
            // is below it, and an aircraft on the ground must not count as under it.
            Self::Agl(feet) if feet <= 0.0 => 0.0,
            Self::Agl(feet) => feet + ground_ft(),
        }
    }
}

/// One volume: everything between two heights inside one outline.
#[derive(Debug, Clone)]
struct Volume {
    name: String,
    class: AirspaceClass,
    floor: Limit,
    ceiling: Limit,
    outline: Vec<LatLon>,
    agency: Option<String>,
    /// The frequencies the archive has with it, as it writes them.
    published: String,
    bounds: Bounds,
}

/// Every volume of an archive.
#[derive(Debug, Clone, Default)]
pub(crate) struct Airspaces {
    volumes: Vec<Volume>,
    cycle: String,
}

/// What the clipped pieces of one volume share.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Shelf {
    key: String,
    name: String,
    class: &'static str,
    floor: (i32, &'static str),
    /// The ceiling, where the archive says it apart from the slab above the floor.
    ceiling: Option<(i32, &'static str)>,
}

#[derive(Debug, Default)]
struct Pieces {
    limits: Option<(AirspaceClass, Limit, Limit)>,
    rings: Vec<Vec<[f64; 2]>>,
    agency: Option<String>,
    published: String,
}

impl Airspaces {
    /// Reads an archive.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, NavDataError> {
        let archive = Archive::open(bytes)?;
        let mut shelves: BTreeMap<Shelf, Pieces> = BTreeMap::new();
        let mut tops: BTreeMap<String, Limit> = BTreeMap::new();
        for tile in archive.tiles(ZOOM)? {
            let features = decode_mvt_airspace_features(&tile.payload, ZOOM, tile.x, tile.y)
                .map_err(|error| NavDataError::Airspace {
                    detail: format!("tile {ZOOM}/{}/{}: {error}", tile.x, tile.y),
                })?;
            for feature in &features {
                raise_top(&mut tops, feature);
                collect(&mut shelves, feature);
            }
        }
        let volumes = shelves
            .into_iter()
            .flat_map(|(shelf, pieces)| {
                let top = shelf.ceiling.is_none().then(|| tops.get(&shelf.key));
                volumes(&shelf, pieces, top.flatten().copied())
            })
            .collect();
        Ok(Self {
            volumes,
            cycle: archive.cycle()?,
        })
    }

    /// How many volumes there are.
    pub(crate) fn len(&self) -> usize {
        self.volumes.len()
    }

    /// The cycle of the archive.
    pub(crate) fn cycle(&self) -> &str {
        &self.cycle
    }

    /// The airspaces within `radius_nm` of `near`, nearest first. `ground_ft` is the height
    /// of the ground at a place, for limits published above it.
    pub(crate) fn near(
        &self,
        near: LatLon,
        radius_nm: f64,
        ground_ft: impl Fn(LatLon) -> f64,
    ) -> Vec<Airspace> {
        let reach = Bounds::around(near, radius_nm);
        let mut found: Vec<(f64, &Volume)> = self
            .volumes
            .iter()
            .filter(|volume| volume.bounds.meets(&reach))
            .map(|volume| (distance_nm(&volume.outline, near), volume))
            .filter(|(distance, _)| *distance <= radius_nm)
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found
            .into_iter()
            .map(|(_, volume)| {
                let ground = || ground_ft(middle(&volume.outline));
                Airspace {
                    name: volume.name.clone(),
                    class: volume.class,
                    floor_ft: volume.floor.msl_ft(ground),
                    ceiling_ft: volume.ceiling.msl_ft(ground),
                    outline: volume.outline.clone(),
                    agency: volume.agency.clone(),
                }
            })
            .collect()
    }

    /// The frequencies of the volume an airspace was made of.
    pub(crate) fn frequencies(&self, space: &Airspace) -> Vec<AirportFrequency> {
        let same = |volume: &&Volume| volume.name == space.name && volume.outline == space.outline;
        let volume = self.volumes.iter().find(same);
        volume.map_or_else(Vec::new, |volume| frequencies::read(&volume.published))
    }
}

/// The class the avionics know an airspace by, or `None` for airspace no pilot is told of:
/// class E covers nearly all of the country.
const fn class(classification: AirspaceClassification) -> Option<AirspaceClass> {
    Some(match classification {
        AirspaceClassification::Controlled { class, .. } => match class {
            ControlledAirspaceClass::ClassB => AirspaceClass::B,
            ControlledAirspaceClass::ClassC => AirspaceClass::C,
            ControlledAirspaceClass::ClassD => AirspaceClass::D,
            ControlledAirspaceClass::ClassE => return None,
        },
        AirspaceClassification::SpecialUse(kind) => match kind {
            SuaKind::Prohibited => AirspaceClass::Prohibited,
            SuaKind::Restricted => AirspaceClass::Restricted,
            SuaKind::Moa => AirspaceClass::Military,
            SuaKind::Warning => AirspaceClass::Warning,
            SuaKind::Alert => AirspaceClass::Alert,
            SuaKind::NationalSecurityArea => AirspaceClass::Other,
        },
    })
}

fn limit(published: VerticalLimit) -> Limit {
    match published.datum {
        AltitudeDatum::Surface => Limit::Agl(0.0),
        AltitudeDatum::Agl => Limit::Agl(f64::from(published.value_ft)),
        AltitudeDatum::Msl | AltitudeDatum::FlightLevel => {
            Limit::Msl(f64::from(published.value_ft))
        }
        AltitudeDatum::Unlimited => Limit::Msl(NO_CEILING_FT),
    }
}

/// Keeps the highest height seen of each airspace. An archive cuts a stepped airspace into
/// slabs, and one without sector ceilings gives a shelf only the top of its own slab.
fn raise_top(tops: &mut BTreeMap<String, Limit>, feature: &DecodedAirspaceFeature) {
    if class(feature.volume.classification).is_none() {
        return;
    }
    let upper = limit(feature.volume.upper);
    let height = |limit: Limit| limit.msl_ft(|| 0.0);
    let top = tops
        .entry(feature.raw_airspace_key.clone())
        .or_insert(upper);
    if height(upper) > height(*top) {
        *top = upper;
    }
}

/// Adds a feature to the volume it is a piece of. A stepped airspace is drawn as walls,
/// floors and roofs: its volumes are its floors, and its walls where they stand on the
/// ground.
fn collect(shelves: &mut BTreeMap<Shelf, Pieces>, feature: &DecodedAirspaceFeature) {
    let volume = &feature.volume;
    let Some(class) = class(volume.classification) else {
        return;
    };
    let is_floor = match feature.part.as_str() {
        "floor" | "full" => true,
        "walls" => volume.lower.value_ft == 0,
        _ => false,
    };
    if !is_floor {
        return;
    }
    let said = feature.part == "full" || feature.sector_upper_ft.is_some();
    let ceiling = feature.sector_ceiling();
    let shelf = Shelf {
        key: feature.raw_airspace_key.clone(),
        name: volume.name.clone(),
        class: volume.classification.class_code(),
        floor: (volume.lower.value_ft, volume.lower.datum.tag()),
        ceiling: said.then(|| (ceiling.value_ft, ceiling.datum.tag())),
    };
    let pieces = shelves.entry(shelf).or_default();
    let agency = volume.controlling_agency.as_ref();
    if let Some(agency) = agency.filter(|agency| !agency.trim().is_empty()) {
        pieces.agency = Some(agency.trim().to_owned());
    }
    if !feature.freqs_raw.is_empty() {
        pieces.published.clone_from(&feature.freqs_raw);
    }
    pieces.limits = Some((class, limit(volume.lower), limit(ceiling)));
    let rings = volume
        .polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.exterior).chain(&polygon.interiors));
    pieces.rings.extend(rings.map(|ring| project(ring)));
}

/// Joins the pieces of a volume. A volume in several parts becomes one for each.
fn volumes(shelf: &Shelf, pieces: Pieces, top: Option<Limit>) -> Vec<Volume> {
    let Some((class, floor, ceiling)) = pieces.limits else {
        return Vec::new();
    };
    // Outer rings and holes are wound opposite ways, so where pieces overlap is still
    // inside, and a hole is still outside.
    let joined = pieces.rings.simplify_shape(FillRule::NonZero);
    joined
        .into_iter()
        .filter_map(|shape| {
            let outline: Vec<LatLon> = shape.into_iter().next()?.into_iter().map(place).collect();
            if area_nm2(&outline) < CRUMB_NM2 {
                return None;
            }
            Some(Volume {
                name: shelf.name.clone(),
                class,
                floor,
                ceiling: top.unwrap_or(ceiling),
                bounds: Bounds::of(&outline)?,
                agency: pieces.agency.clone(),
                published: pieces.published.clone(),
                outline,
            })
        })
        .collect()
}

/// A ring on the Mercator square. Pieces cut from one outline meet exactly on it.
fn project(ring: &[GeodeticPosition]) -> Vec<[f64; 2]> {
    ring.iter()
        .map(|at| {
            let x = (at.longitude_deg + 180.0) / 360.0;
            let y = at.latitude_deg.to_radians().tan().asinh() / std::f64::consts::PI;
            [x, (1.0 - y) / 2.0]
        })
        .collect()
}

fn place([x, y]: [f64; 2]) -> LatLon {
    let lat = ((1.0 - 2.0 * y) * std::f64::consts::PI).sinh().atan();
    LatLon::new(lat.to_degrees(), x * 360.0 - 180.0)
}

/// `at` on a flat map around `centre`, nautical miles east and north. Over the size of an
/// airspace the Earth's curve moves nothing by more than the outline's own tolerance.
fn flat(at: LatLon, centre: LatLon) -> [f64; 2] {
    let east = (at.lon_deg - centre.lon_deg + 180.0).rem_euclid(360.0) - 180.0;
    [
        east * centre.lat_deg.to_radians().cos() * 60.0,
        (at.lat_deg - centre.lat_deg) * 60.0,
    ]
}

fn edges(outline: &[LatLon], centre: LatLon) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    let ring = outline.iter().map(move |at| flat(*at, centre));
    ring.clone().zip(ring.cycle().skip(1))
}

fn area_nm2(outline: &[LatLon]) -> f64 {
    let Some(first) = outline.first() else {
        return 0.0;
    };
    let twice: f64 = edges(outline, *first)
        .map(|([ax, ay], [bx, by])| ax * by - bx * ay)
        .sum();
    twice.abs() / 2.0
}

/// Distance from `at` to the airspace, zero inside it.
fn distance_nm(outline: &[LatLon], at: LatLon) -> f64 {
    let mut inside = false;
    let mut nearest = f64::INFINITY;
    for ([ax, ay], [bx, by]) in edges(outline, at) {
        if (ay > 0.0) != (by > 0.0) && ax - ay * (bx - ax) / (by - ay) > 0.0 {
            inside = !inside;
        }
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx * dx + dy * dy;
        let share = if length > 0.0 {
            (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        nearest = nearest.min((ax + share * dx).hypot(ay + share * dy));
    }
    if inside { 0.0 } else { nearest }
}

/// The mean corner of `outline`, to look up the ground under it.
fn middle(outline: &[LatLon]) -> LatLon {
    let count = outline.len().max(1) as f64;
    let sum = outline.iter().fold([0.0, 0.0], |[lat, lon], at| {
        [lat + at.lat_deg, lon + at.lon_deg]
    });
    LatLon::new(sum[0] / count, sum[1] / count)
}
