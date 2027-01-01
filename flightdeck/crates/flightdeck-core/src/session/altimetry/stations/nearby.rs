//! Keep the incumbent for the dial. Always sort the three page rows by distance.
use super::{FEET_TO_METRES, LatLon, Report, Reports, Station, airport};
use flightdeck_ownship::altimetry::{
    HPA_PER_INCH, Indication, LocalReport, WeatherArea,
    limits::{HANDOFF_NM, RANGE_NM, ROWS},
};
use great_circle::{METRES_PER_NM, Sphere};

const MOVE_NM: f64 = 0.2;
const REFRESH_MS: u64 = 5000;
// Great-circle round trips can differ by a few millionths of a metre.
const ROUNDING_NM: f64 = 1e-9;

#[derive(Default, Clone)]
pub(in crate::session::altimetry) struct Nearby {
    pub(in crate::session::altimetry) station: Option<Station>,
    pub(in crate::session::altimetry) airport: Option<(String, f64)>,
    rows: Vec<Station>,
    stale: Option<String>,
}

pub(super) struct Search {
    origin: LatLon,
    start: u64,
    pub(super) until: u64,
    ground: bool,
    field_center: Option<LatLon>,
    result: Nearby,
    movement: f64,
}

fn distance_nm(a: LatLon, b: LatLon) -> f64 {
    Sphere::EARTH.distance_m(a, b) / METRES_PER_NM
}

fn station((id, r, distance_nm): (&str, &Report, f64)) -> Station {
    Station {
        id: id.into(),
        in_hg: r.inches,
        observed: r.issued,
        distance_nm,
        elevation_ft: flightbag_airports::builtin()
            .by_code(id)
            .map(|(_, apt)| f64::from(apt.elevation_msl_m) / FEET_TO_METRES),
    }
}

impl Report {
    fn minutes(&self, now: u64) -> u64 {
        self.age_ms
            .saturating_add(now.saturating_sub(self.received))
            / 60_000
    }
}

impl Reports {
    pub(in crate::session::altimetry) fn nearby(
        &mut self,
        pos: LatLon,
        now: u64,
        ground: bool,
    ) -> Nearby {
        if let Some(found) = self.cached(pos, now, ground) {
            return found;
        }
        let (mut result, until, movement) = self.nearest(pos, now);
        let field = if ground { airport(pos) } else { None };
        let field_center = field.as_ref().map(|f| f.center);
        result.airport = field.map(|f| f.field);
        self.cache = Some(Search {
            origin: pos,
            start: now,
            until,
            ground,
            field_center,
            result: result.clone(),
            movement,
        });
        result
    }

    fn cached(&self, pos: LatLon, now: u64, ground: bool) -> Option<Nearby> {
        let search = self.cache.as_ref()?;
        if now < search.start || now >= search.until || (ground && !search.ground) {
            return None;
        }
        let moved = pos != search.origin;
        if moved && distance_nm(pos, search.origin) > search.movement + ROUNDING_NM {
            return None;
        }
        let mut found = search.result.clone();
        if !ground
            || moved
                && search.field_center.is_some_and(|p| {
                    Sphere::EARTH.distance_m(pos, p) > super::FIELD_RADIUS_KM * 1000.
                })
        {
            found.airport = None;
        }
        if moved {
            for s in found.station.iter_mut().chain(&mut found.rows) {
                s.distance_nm = distance_nm(pos, self.entries.get(&s.id)?.position);
                if s.distance_nm > RANGE_NM {
                    return None;
                }
            }
            found
                .rows
                .sort_by(|a, b| a.distance_nm.total_cmp(&b.distance_nm));
        }
        Some(found)
    }

    fn nearest(&self, pos: LatLon, now: u64) -> (Nearby, u64, f64) {
        #[cfg(test)]
        super::tests::REPORT_SCANS.set(super::tests::REPORT_SCANS.get().wrapping_add(1));
        let current = self.cache.as_ref().and_then(|c| c.result.station.as_ref());
        let mut until = now.saturating_add(REFRESH_MS);
        let mut movement = MOVE_NM;
        let mut candidates = Vec::with_capacity(ROWS + 1);
        let mut incumbent = None;
        let mut stale = None;
        let mut closest_old = f64::INFINITY;
        for (id, r) in &self.entries {
            let nm = distance_nm(pos, r.position);
            if !nm.is_finite() {
                continue;
            }
            if nm > RANGE_NM {
                movement = movement.min(nm - RANGE_NM);
                continue;
            }
            if r.expires <= now {
                if nm < closest_old {
                    stale = Some(id.clone());
                    closest_old = nm;
                }
                continue;
            }
            until = until.min(r.expires);
            let candidate = (id.as_str(), r, nm);
            if current.is_some_and(|s| s.id == *id) {
                incumbent = Some(candidate);
            }
            if candidates.len() < ROWS + 1
                || candidates.last().is_some_and(|&(_, _, last)| nm < last)
            {
                candidates.push(candidate);
                candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
                candidates.truncate(ROWS + 1);
            }
        }
        // On short moves the fourth station can enter the list only after
        // travelling at least half the distance gap to the third.
        if candidates.len() > ROWS
            && let Some((_, _, next)) = candidates.pop()
            && let Some((_, _, last)) = candidates.last()
        {
            movement = movement.min((next - last) / 2.);
        }
        let best = candidates.first().copied();
        let chosen = match (incumbent, best) {
            (Some(old), Some(new)) if old.2 - new.2 + ROUNDING_NM < HANDOFF_NM => Some(old),
            (_, best) => best,
        };
        let result = Nearby {
            station: chosen.map(station),
            rows: candidates.into_iter().map(station).collect(),
            stale,
            airport: None,
        };
        (result, until, movement)
    }

    pub(in crate::session::altimetry) fn publish(
        &self,
        out: &mut Indication,
        near: Nearby,
        pos: Option<LatLon>,
        now: u64,
        dial: &flightdeck_ownship::altimetry::Altimeter,
    ) {
        out.weather_area = pos.map(area);
        out.reports = near
            .rows
            .into_iter()
            .filter_map(|station| {
                let r = self.entries.get(&station.id)?;
                Some(LocalReport {
                    hpa: (station.in_hg * HPA_PER_INCH).round(),
                    age_minutes: r.minutes(now),
                    token: r.token,
                    in_use: dial.selected_report() == Some(r.token),
                    station,
                })
            })
            .collect();
        out.offer_token = out
            .offer
            .as_ref()
            .filter(|_| dial.dock_offer(out))
            .and_then(|s| self.entries.get(&s.id))
            .map(|r| r.token);
        if out.reports.is_empty() {
            out.weather_reason = Some(if pos.is_none() {
                "No position".into()
            } else if let Some(r) = near.stale.and_then(|id| self.entries.get(&id)) {
                let minutes = r.minutes(now);
                if minutes < 120 {
                    format!("Nearest report is {minutes} min old")
                } else {
                    format!("Nearest report is {} h old", minutes / 60)
                }
            } else if self.entries.is_empty() {
                "No weather received".into()
            } else {
                "No reports within 100 NM".into()
            });
        }
    }

    pub(in crate::session::altimetry) fn expire(
        &self,
        out: &mut Indication,
        located: bool,
        now: u64,
    ) {
        if !located {
            out.reports.clear();
            out.weather_area = None;
            out.weather_reason = Some("No position".into());
            return;
        }
        out.reports.retain_mut(|row| {
            let Some(r) = self.entries.get(&row.station.id) else {
                return false;
            };
            row.age_minutes = r.minutes(now);
            r.token == row.token && r.expires > now
        });
        if out.reports.is_empty() && out.weather_reason.is_none() {
            out.weather_reason = Some("No current reports".into());
        }
    }
}

// Send the whole degree cell and a 100 NM buffer. Include the widest
// parallel reached by the search. Never send the fix or an aircraft ID.
fn area(pos: LatLon) -> WeatherArea {
    let lat = pos.lat_deg.floor() as i32;
    let lon = pos.lon_deg.floor() as i32;
    let south = (lat - 2).max(-90);
    let north = (lat + 3).min(90);
    let widest = f64::from(south.abs().max(north.abs()));
    let span = (RANGE_NM / (59. * widest.to_radians().cos()))
        .ceil()
        .min(180.) as i32;
    let west = lon - span;
    let east = lon + 1 + span;
    WeatherArea {
        south,
        north,
        west: west.max(-180),
        east: east.min(180),
    }
}
