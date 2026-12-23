//! Who may land where, and the heliports and seaplane bases, from a waypoint pack.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use flightbag_core::waypoints::{
    FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_FUEL, FLAG_APT_MILITARY, FLAG_APT_PRIVATE,
};
use flightbag_core::{AirportDatabase, NavPointKind, NavPointRecord, SimWptIndex};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Airport, AirportMark, NavPoint, PointKind, Site, Surface, Usage};

use crate::airports::by_code_at;
use crate::grid::Bounds;
use crate::places::{Place, Places};

const FEET_PER_RUNWAY_UNIT: f64 = 100.0;

/// What a waypoint pack says of landing places.
#[derive(Debug, Clone)]
pub(crate) struct Landings {
    /// What lands at an airport and the pack's flags of it, by its identifier.
    known: BTreeMap<String, (Site, u32)>,
    /// The pack has flags at all; the oldest have none.
    flagged: bool,
    /// The heliports and seaplane bases, kept apart so that no aeroplane is offered one as
    /// an airport.
    others: Places,
}

impl Default for Landings {
    fn default() -> Self {
        Self {
            known: BTreeMap::new(),
            flagged: false,
            others: Places::new(Vec::new()),
        }
    }
}

const fn site(kind: NavPointKind) -> Option<Site> {
    match kind {
        NavPointKind::Airport => Some(Site::Land),
        NavPointKind::Heliport => Some(Site::Heliport),
        NavPointKind::SeaplaneBase => Some(Site::Water),
        _ => None,
    }
}

/// Who may use an airport with these flags.
const fn usage(flags: u32) -> Usage {
    if flags & FLAG_APT_MILITARY != 0 {
        Usage::Military
    } else if flags & FLAG_APT_PRIVATE != 0 {
        Usage::Private
    } else {
        Usage::Public
    }
}

impl Landings {
    /// What `pack` says. Its airports that are among `airports` go by the identifier they
    /// have there.
    pub(crate) fn read(pack: &SimWptIndex, airports: &AirportDatabase) -> Self {
        let mut known = BTreeMap::new();
        let mut others = Vec::new();
        for record in pack.records() {
            let Some(site) = site(record.kind) else {
                continue;
            };
            let at = LatLon::new(record.lat_deg, record.lon_deg);
            let embedded = by_code_at(airports, &record.ident, at);
            let ident = embedded.map_or_else(
                || record.ident.clone(),
                |airport| airport.ids.primary.to_string(),
            );
            if site != Site::Land && embedded.is_none() {
                others.push(place(record, at));
            }
            known.insert(ident, (site, record.flags));
        }
        Self {
            flagged: known.values().any(|(_, flags)| *flags != 0),
            known,
            others: Places::new(others),
        }
    }

    /// Adds what the pack says to what else is known of `airport`.
    pub(crate) fn complete(&self, airport: &mut Airport) {
        let Some((site, flags)) = self.known.get(&airport.point.ident) else {
            return;
        };
        airport.site = *site;
        if !self.flagged {
            return;
        }
        let has = |flag| flags & flag != 0;
        airport.fuel = Some(has(FLAG_APT_HAS_FUEL));
        airport.usage = usage(*flags);
    }

    /// What the runways of the airport `ident` are made of.
    pub(crate) fn surface(&self, ident: &str) -> Surface {
        match self.known.get(ident).filter(|_| self.flagged) {
            Some((_, flags)) if flags & FLAG_APT_HARD_SURFACE != 0 => Surface::Hard,
            Some(_) => Surface::Soft,
            None => Surface::Unknown,
        }
    }

    /// Up to `limit` heliports and seaplane bases in `bounds` as a chart marks them, those
    /// anyone may use first.
    pub(crate) fn marks(&self, bounds: &Bounds, limit: usize) -> Vec<AirportMark> {
        let points = self
            .others
            .within(bounds, &[PointKind::Airport], usize::MAX);
        let mut marks: Vec<AirportMark> = points
            .into_iter()
            .filter_map(|point| {
                let (site, flags) = self.known.get(&point.ident)?;
                Some(AirportMark {
                    site: *site,
                    surface: Surface::Unknown,
                    serviced: flags & FLAG_APT_HAS_FUEL != 0,
                    usage: usage(*flags),
                    instrument: false,
                    point,
                })
            })
            .collect();
        marks.sort_by_key(|mark| mark.usage.is_restricted());
        marks.truncate(limit);
        marks
    }

    /// The heliports and seaplane bases.
    pub(crate) const fn others(&self) -> &Places {
        &self.others
    }
}

fn place(record: &NavPointRecord, at: LatLon) -> Place {
    let (name, city) = record
        .name
        .rsplit_once(" - ")
        .unwrap_or((record.name.as_str(), ""));
    let mut point = NavPoint::new(record.ident.clone(), PointKind::Airport, at);
    name.clone_into(&mut point.name);
    point.region.clone_from(&record.state);
    point.longest_runway_ft =
        (record.aux1 > 0).then(|| f64::from(record.aux1) * FEET_PER_RUNWAY_UNIT);
    Place {
        point,
        city: city.to_owned(),
        unlisted: false,
    }
}
