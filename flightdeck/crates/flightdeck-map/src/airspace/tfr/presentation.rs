//! A geographic band is painted once even when multiple facilities publish it.

use super::{Listing, TfrCatalog, schedule::Window, xml::Area};
use crate::airspace::query::{
    InspectedAirspaceHit,
    geom::point_in_polygons,
    limit_words::{limits_in_words, limits_on_the_map},
};
use flightbag_core::{AirspacePolygon, VerticalLimit};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use time::OffsetDateTime;
use world_core::GeodeticPosition;

/// Flattened Graphic TFR area snapshot exported for cross-source fusion and 3D SVS extrusion.
#[derive(Clone, Debug, PartialEq)]
pub struct TfrAreaSnapshot {
    /// FDC identifier (`"6/3491"`).
    pub fdc_id: String,
    /// Issuing facility (`"ZMA"`, `"ZDC"`).
    pub facility: String,
    /// FAA TFR category (`"VIP"`, `"SPACE OPERATIONS"`, `"HAZARDS"`).
    pub category: String,
    /// Affected city / location label.
    pub location: String,
    /// Area label (`"Area A"`).
    pub label: String,
    /// Lower vertical limit.
    pub lower: VerticalLimit,
    /// Upper vertical limit.
    pub upper: VerticalLimit,
    /// Closed `[lon, lat]` outer ring vertices.
    pub ring_lon_lat: Vec<[f64; 2]>,
    /// Whether this area's schedule window is active at query `now`.
    pub active_now: bool,
    /// Active or next upcoming schedule window start (UTC Unix seconds).
    pub window_start: Option<i64>,
    /// Active or next upcoming schedule window end (UTC Unix seconds).
    pub window_end: Option<i64>,
}

/// A time-resolved FAA layer, including coverage for the layer controls.
#[derive(Debug, Serialize)]
pub struct TfrOverlay {
    /// Chart features with UTC status and original vertical references.
    pub geojson: String,
    /// Number of notices in the index, including notices without any graphic.
    pub listed: usize,
    /// FDC identifiers represented by current or upcoming polygons.
    pub mapped_ids: Vec<String>,
    /// Fully timed graphics that can replace duplicate map features from a briefing.
    pub timed_ids: Vec<String>,
    /// Number of missing or invalid downloads.
    pub pending: usize,
    /// Earliest start or end requiring a redraw, in UTC seconds.
    pub next_change: Option<i64>,
    /// UTC seconds when the index was fetched, independent of replay time.
    pub checked_at: i64,
}

struct Occurrence<'a> {
    listing: &'a Listing,
    window: Option<Window>,
}

struct Band<'a> {
    area: &'a Area,
    times: Vec<Occurrence<'a>>,
}

impl TfrCatalog {
    /// Builds both the iPad and WASM rendering input. A stale feed cannot establish active status.
    #[must_use]
    pub fn overlay(&self, now: i64, stale: bool) -> TfrOverlay {
        self.overlay_excluding(now, stale, &BTreeSet::new())
    }

    /// Builds the time-resolved FAA layer while excluding FDC IDs retired by authoritative tombstones.
    #[must_use]
    pub fn overlay_excluding(
        &self,
        now: i64,
        stale: bool,
        excluded_ids: &BTreeSet<String>,
    ) -> TfrOverlay {
        let mut mapped = BTreeSet::new();
        let mut unknown = BTreeSet::new();
        let mut next_change = None;
        let mut features = Vec::new();
        for band in self.bands_excluding(now, excluded_ids) {
            for time in &band.times {
                mapped.insert(time.listing.notam_id.clone());
                if let Some(w) = time.window {
                    let change = if w.active(now) { w.end } else { Some(w.start) };
                    next_change = next_change.into_iter().chain(change).min();
                } else {
                    unknown.insert(time.listing.notam_id.clone());
                }
            }
            if let Some(feature) = band.feature(now, stale) {
                features.push(feature);
                features.extend(band.label(now, stale));
            }
        }
        let listed = self
            .notices
            .iter()
            .filter(|n| !excluded_ids.contains(&n.listing.notam_id))
            .count();
        let pending = self
            .notices
            .iter()
            .filter(|n| n.areas.is_none() && !excluded_ids.contains(&n.listing.notam_id))
            .count();
        TfrOverlay {
            geojson: json!({"type":"FeatureCollection","features":features}).to_string(),
            listed,
            timed_ids: if stale {
                Vec::new()
            } else {
                mapped.difference(&unknown).cloned().collect()
            },
            mapped_ids: mapped.into_iter().collect(),
            pending,
            next_change,
            checked_at: self.checked_at,
        }
    }

    /// Inspect the same footprints as the rendered layer without requiring an offline NASR pack.
    #[must_use]
    pub fn hits_at(&self, now: i64, stale: bool, lat: f64, lon: f64) -> Vec<InspectedAirspaceHit> {
        self.hits_at_excluding(now, stale, lat, lon, &BTreeSet::new())
    }

    /// Inspect active or upcoming Graphic TFR footprints excluding tombstone-retired FDC IDs.
    #[must_use]
    pub fn hits_at_excluding(
        &self,
        now: i64,
        stale: bool,
        lat: f64,
        lon: f64,
        excluded_ids: &BTreeSet<String>,
    ) -> Vec<InspectedAirspaceHit> {
        self.bands_excluding(now, excluded_ids)
            .into_iter()
            .filter_map(|band| {
                let polys = [band.polygon()];
                if !point_in_polygons(&polys, lat, lon) {
                    return None;
                }
                let center = band.anchor()?;
                band.hit(now, stale, center)
            })
            .collect()
    }

    /// Returns flattened active and upcoming XNOTAM area snapshots for 3D SVS and fusion.
    #[must_use]
    pub fn active_or_upcoming_areas(&self, now: i64) -> Vec<TfrAreaSnapshot> {
        let mut out = Vec::new();
        for band in self.bands_excluding(now, &BTreeSet::new()) {
            let Some(primary) = band.primary(now) else {
                continue;
            };
            let active_now = band
                .times
                .iter()
                .any(|t| t.window.is_some_and(|w| w.active(now)));
            out.push(TfrAreaSnapshot {
                fdc_id: primary.listing.notam_id.clone(),
                facility: primary.listing.facility.clone(),
                category: primary.listing.category.clone(),
                location: band.area.location.clone(),
                label: band.area.label.clone(),
                lower: band.area.lower,
                upper: band.area.upper,
                ring_lon_lat: band.area.ring.clone(),
                active_now,
                window_start: primary.window.map(|w| w.start),
                window_end: primary.window.and_then(|w| w.end),
            });
        }
        out
    }

    fn bands_excluding(&self, now: i64, excluded_ids: &BTreeSet<String>) -> Vec<Band<'_>> {
        let mut bands = Vec::<Band<'_>>::new();
        for n in &self.notices {
            if excluded_ids.contains(&n.listing.notam_id) {
                continue;
            }
            for area in n.areas.iter().flatten() {
                let times: Vec<_> = match &area.schedules {
                    Some(schedules) => schedules
                        .iter()
                        .filter_map(|s| s.next(now))
                        .map(Some)
                        .collect(),
                    None => vec![None],
                };
                if times.is_empty() {
                    continue;
                }
                let times = times.into_iter().map(|window| Occurrence {
                    listing: &n.listing,
                    window,
                });
                if let Some(band) = bands.iter_mut().find(|b| {
                    b.area.lower == area.lower
                        && b.area.upper == area.upper
                        && b.area.ring == area.ring
                }) {
                    band.times.extend(times);
                } else {
                    bands.push(Band {
                        area,
                        times: times.collect(),
                    });
                }
            }
        }
        for band in &mut bands {
            band.times
                .sort_by_key(|t| t.window.map(|w| (w.start, w.end)));
        }
        bands
    }
}

impl Band<'_> {
    // Tile clipping can turn a single polygon into a separate label in each tile.
    // Use one point in the widest interior span across the middle latitude. A
    // vertex average can fall outside an indented boundary or hug a dense arc.
    fn anchor(&self) -> Option<(f64, f64)> {
        let ring = &self.area.ring;
        let mut latitudes = ring.iter().map(|[_, y]| *y);
        let first = latitudes.next()?;
        let (lo, hi) = latitudes.fold((first, first), |(lo, hi), y| (lo.min(y), hi.max(y)));
        let lat = (lo + hi) * 0.5;
        let mut crossings = Vec::new();
        for [[x1, y1], [x2, y2]] in ring.array_windows::<2>() {
            if (*y1 > lat) != (*y2 > lat) {
                crossings.push(x1 + (lat - y1) * (x2 - x1) / (y2 - y1));
            }
        }
        crossings.sort_by(f64::total_cmp);
        let [left, right] = crossings
            .as_chunks::<2>()
            .0
            .iter()
            .max_by(|[a, b], [c, d]| (b - a).total_cmp(&(d - c)))?;
        Some((lat, (left + right) * 0.5))
    }

    fn polygon(&self) -> AirspacePolygon {
        AirspacePolygon {
            exterior: self
                .area
                .ring
                .iter()
                .map(|&[lon, lat]| GeodeticPosition::wgs84(lat, lon, 0.0))
                .collect(),
            interiors: Vec::new(),
        }
    }

    fn summary(&self) -> String {
        limits_on_the_map(self.area.lower, self.area.upper)
    }

    fn status(&self, now: i64, stale: bool) -> &'static str {
        if stale {
            "STALE"
        } else if self
            .times
            .iter()
            .any(|t| t.window.is_some_and(|w| w.active(now)))
        {
            "ACTIVE"
        } else if self.times.iter().any(|t| t.window.is_none()) {
            "CHECK NOTAM"
        } else {
            "SCHEDULED"
        }
    }

    fn primary(&self, now: i64) -> Option<&Occurrence<'_>> {
        self.times
            .iter()
            .find(|t| t.window.is_some_and(|w| w.active(now)))
            .or_else(|| self.times.first())
    }

    fn properties(&self, primary: &Occurrence<'_>, status: &str) -> Value {
        let lower = self.area.lower;
        let upper = self.area.upper;
        json!({
            "class":"TFR", "tfr_status":status,
            "ident":primary.listing.notam_id, "name":self.area.location,
            "lower_ft":lower.value_ft, "lower_datum":lower.datum.tag(),
            "upper_ft":upper.value_ft, "upper_datum":upper.datum.tag(),
            "lower_exclusive":lower.exclusive, "upper_exclusive":upper.exclusive,
        })
    }

    fn feature(&self, now: i64, stale: bool) -> Option<Value> {
        let properties = self.properties(self.primary(now)?, self.status(now, stale));
        Some(json!({
            "type":"Feature",
            "properties":properties,
            "geometry":{"type":"Polygon","coordinates":[self.area.ring]}
        }))
    }

    fn label(&self, now: i64, stale: bool) -> Option<Value> {
        let (lat, lon) = self.anchor()?;
        let first = self.primary(now)?;
        let status = self.status(now, stale);
        let label = format!(
            "TFR · {status}\n{}\n{}",
            self.summary(),
            window_text(first.window)
        );
        let mut properties = self.properties(first, status);
        properties
            .as_object_mut()?
            .insert("tfr_label".into(), json!(label));
        Some(json!({
            "type":"Feature",
            "properties":properties,
            "geometry":{"type":"Point","coordinates":[lon,lat]}
        }))
    }

    fn hit(&self, now: i64, stale: bool, center: (f64, f64)) -> Option<InspectedAirspaceHit> {
        let first = self.primary(now)?;
        let a = self.area;
        let status = self.status(now, stale);
        let primary = self.times.iter().filter(|t| t.window == first.window);
        let ids = primary
            .clone()
            .map(|t| t.listing.notam_id.as_str())
            .collect::<Vec<_>>();
        let agencies = primary
            .map(|t| t.listing.facility.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let notices = self
            .times
            .iter()
            .map(|t| format!("FDC {}, {}", t.listing.notam_id, window_text(t.window)))
            .collect::<Vec<_>>();
        let feature = self.feature(now, stale)?;
        Some(InspectedAirspaceHit {
            airspace_key: format!("TFR:{}:{}", first.listing.notam_id, a.label),
            ident: format!("FDC {}", ids.join(", ")),
            name: format!("{} · {}", a.location, first.listing.category),
            class_code: "TFR".to_owned(),
            local_type: status.to_owned(),
            lower_ft: a.lower.value_ft,
            upper_ft: a.upper.value_ft,
            lower_datum: a.lower.datum.tag().to_owned(),
            upper_datum: a.upper.datum.tag().to_owned(),
            lower_exclusive: a.lower.exclusive,
            upper_exclusive: a.upper.exclusive,
            lower_min_agl_ft: None,
            upper_min_agl_ft: None,
            altitude_summary: limits_in_words(a.lower, a.upper),
            agency: agencies.join(", "),
            hours: window_text(first.window),
            is_enroute_blanket: false,
            center_lat: center.0,
            center_lon: center.1,
            frequencies: Vec::new(),
            remarks: format!(
                "{}\n\nFAA graphic. Check the full NOTAM for conditions and exceptions.",
                notices.join("\n")
            ),
            cruise_table: None,
            outline_geojson: json!({"type":"FeatureCollection","features":[feature]}).to_string(),
        })
    }
}

fn window_text(window: Option<Window>) -> String {
    let Some(window) = window else {
        return "Check the NOTAM".to_owned();
    };
    let Ok(start) = OffsetDateTime::from_unix_timestamp(window.start) else {
        return "Check the NOTAM".to_owned();
    };
    let begin = date_time(start);
    match window
        .end
        .and_then(|t| OffsetDateTime::from_unix_timestamp(t).ok())
    {
        Some(end) if end.date() == start.date() => {
            format!("{begin}Z to {:02}:{:02}Z", end.hour(), end.minute())
        }
        Some(end) => format!("{begin}Z to {}Z", date_time(end)),
        None => format!("{begin}Z until further notice"),
    }
}

fn date_time(value: OffsetDateTime) -> String {
    let month = value.month().to_string();
    format!(
        "{} {} {:02}:{:02}",
        value.day(),
        month.get(..3).unwrap_or(&month),
        value.hour(),
        value.minute()
    )
}
