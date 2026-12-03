//! The plan on the EFB map: the flight plan and its progress, what a host draws over it,
//! the basemap under it, and where its fixes fall on each view, for labels and picking.

use serde_json::json;
use sim_flightdeck::route_editor::{RouteLegHit, nearest_route_leg_hit};

use super::airports::AirportOverlayState;
use super::plan_style::{OUTLINES_SOURCE, SATELLITE_LAYER, TRACKS_SOURCE};
use super::{EfbDisplayMode, EfbMapSurface, EfbTracks, FixId, FlightPlan, RouteProgress};
use crate::{
    EfbFrameMarks, MapAdapterError,
    chart_symbology::{screen_positions, unproject_screen_position_on},
    runtime::sample_point_msl,
};

/// What lies under the plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EfbBasemap {
    /// The dark aeronautical chart.
    #[default]
    Chart,
    /// Satellite imagery.
    Satellite,
}

/// A fix under a point of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixPick {
    /// The fix.
    pub id: FixId,
    /// Its position in fly order.
    pub index: usize,
    /// How far the point is from it, physical pixels.
    pub distance_px: f32,
}

/// Live rubber-band leg split preview while dragging a flight-plan leg on the EFB map.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteLegDragPreview {
    /// Zero-based index of the dragged leg (`fixes[leg_index] -> fixes[leg_index + 1]`).
    pub leg_index: usize,
    /// Origin endpoint `[lat_deg, lon_deg]`.
    pub from_deg: [f64; 2],
    /// Terminus endpoint `[lat_deg, lon_deg]`.
    pub to_deg: [f64; 2],
    /// Dragged insertion coordinate `[lat_deg, lon_deg]` (snapped when near an airport).
    pub cursor_deg: [f64; 2],
    /// Snapped airport identifier when dragging onto an airport.
    pub snapped_ident: Option<String>,
}

/// The plan as last given to the map.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PlanState {
    pub(super) plan: FlightPlan,
    pub(super) progress: RouteProgress,
    pub(super) tracks: EfbTracks,
    pub(super) frame_marks: EfbFrameMarks,
    pub(super) basemap: EfbBasemap,
    pub(super) leg_drag_preview: Option<RouteLegDragPreview>,
    pub(super) airports: AirportOverlayState,
}

impl EfbMapSurface {
    /// The flight plan drawn.
    #[must_use]
    pub const fn flight_plan(&self) -> &FlightPlan {
        &self.plan.plan
    }

    /// The progress along it drawn.
    #[must_use]
    pub const fn route_progress(&self) -> RouteProgress {
        self.plan.progress
    }

    /// Stores `plan` and `progress` for crisp screen-space [`OverlayMesh`] route rendering.
    pub fn set_route(
        &mut self,
        plan: &FlightPlan,
        progress: RouteProgress,
    ) -> Result<(), MapAdapterError> {
        self.plan.plan = plan.clone();
        self.plan.progress = progress;
        Ok(())
    }

    /// Updates or clears the live rubber-band route-leg drag preview overlay.
    pub fn set_leg_drag_preview(&mut self, preview: Option<RouteLegDragPreview>) {
        self.plan.leg_drag_preview = preview;
    }

    /// Lays `marks` over the frames drawn from now on.
    pub const fn set_frame_marks(&mut self, marks: EfbFrameMarks) {
        self.plan.frame_marks = marks;
    }

    /// The marks laid over each frame.
    #[must_use]
    pub const fn frame_marks(&self) -> EfbFrameMarks {
        self.plan.frame_marks
    }

    /// What is drawn over the plan besides it.
    #[must_use]
    pub const fn tracks(&self) -> &EfbTracks {
        &self.plan.tracks
    }

    /// Draws `tracks` over the plan. Each change re-tessellates the tracks, so a host
    /// with growing tracks hands them over at a modest rate.
    pub fn set_tracks(&mut self, tracks: EfbTracks) -> Result<(), MapAdapterError> {
        if tracks == self.plan.tracks {
            return Ok(());
        }
        if tracks.lines != self.plan.tracks.lines || tracks.marks != self.plan.tracks.marks {
            self.set_geojson_value(TRACKS_SOURCE, tracks.geojson())?;
        }
        if tracks.outlines != self.plan.tracks.outlines {
            self.set_geojson_value(OUTLINES_SOURCE, tracks.outlines_geojson())?;
        }
        self.plan.tracks = tracks;
        Ok(())
    }

    /// The basemap under the plan.
    #[must_use]
    pub const fn basemap(&self) -> EfbBasemap {
        self.plan.basemap
    }

    /// Draws the plan over `basemap`.
    pub fn set_basemap(&mut self, basemap: EfbBasemap) -> Result<(), MapAdapterError> {
        let visibility = match basemap {
            EfbBasemap::Chart => "none",
            EfbBasemap::Satellite => "visible",
        };
        self.mutate(SATELLITE_LAYER, |style| {
            style.set_layout_property(SATELLITE_LAYER, "visibility", json!(visibility))
        })?;
        self.plan.basemap = basemap;
        Ok(())
    }

    /// Where each fix of the plan falls on `mode`'s view as it last drew, physical
    /// pixels from its top left, in fly order; `None` behind the globe.
    #[must_use]
    pub fn fix_positions(&self, mode: EfbDisplayMode) -> Vec<Option<[f32; 2]>> {
        let points: Vec<[f64; 2]> = self
            .plan
            .plan
            .fixes
            .iter()
            .map(|fix| [fix.lat_deg, fix.lon_deg])
            .collect();
        let Some(spec) = self.camera_spec(mode) else {
            return vec![None; points.len()];
        };
        let at = |lat: f64, lon: f64| sample_point_msl(&self.map, lat, lon);
        let ground = self.ground(&spec, &at);
        screen_positions(
            (&spec, self.size_of(mode), self.pixel_ratio()),
            ground,
            &points,
        )
    }

    /// Where the frame marks' true position falls on `mode`'s view as it last drew,
    /// physical pixels from its top left, for a host that labels the mark; `None`
    /// without the mark, and behind the globe.
    #[must_use]
    pub fn truth_mark_position(&self, mode: EfbDisplayMode) -> Option<[f32; 2]> {
        let truth_deg = self.plan.frame_marks.truth_deg?;
        let spec = self.camera_spec(mode)?;
        let at = |lat: f64, lon: f64| sample_point_msl(&self.map, lat, lon);
        let ground = self.ground(&spec, &at);
        screen_positions(
            (&spec, self.size_of(mode), self.pixel_ratio()),
            ground,
            &[truth_deg],
        )
        .into_iter()
        .next()
        .flatten()
    }

    /// Centres the focused view on `(lat_deg, lon_deg)` in [`super::EfbFollowMode::FreePan`],
    /// optionally setting its zoom within [`super::EFB_ZOOM_RANGE`].
    pub fn jump_to(&mut self, lat_deg: f64, lon_deg: f64, zoom: Option<f64>) {
        self.camera_mut().jump_to(lat_deg, lon_deg, zoom);
    }

    /// `[lat_deg, lon_deg]` under physical pixel `at_px` on `mode`'s view (taking loaded terrain
    /// elevation at view centre into account); `None` beyond the globe limb or for non-finite inputs.
    #[must_use]
    pub fn screen_to_geodetic(&self, mode: EfbDisplayMode, at_px: [f32; 2]) -> Option<[f64; 2]> {
        let spec = self.camera_spec(mode)?;
        let at = |lat: f64, lon: f64| sample_point_msl(&self.map, lat, lon);
        let ground = self.ground(&spec, &at);
        unproject_screen_position_on(
            (&spec, self.size_of(mode), self.pixel_ratio()),
            ground,
            at_px,
        )
    }

    /// The fix nearest `at_px` (physical pixels on `mode`'s view) within `radius_px`.
    #[must_use]
    pub fn pick_fix(
        &self,
        mode: EfbDisplayMode,
        at_px: [f32; 2],
        radius_px: f32,
    ) -> Option<FixPick> {
        let [x, y] = at_px;
        self.fix_positions(mode)
            .into_iter()
            .zip(&self.plan.plan.fixes)
            .enumerate()
            .filter_map(|(index, (position, fix))| {
                let [fx, fy] = position?;
                let distance_px = (fx - x).hypot(fy - y);
                (distance_px <= radius_px).then_some(FixPick {
                    id: fix.id,
                    index,
                    distance_px,
                })
            })
            .min_by(|a, b| a.distance_px.total_cmp(&b.distance_px))
    }

    /// Picks the flight-plan leg nearest `at_px` (physical texture pixels on `mode`'s view)
    /// within `radius_px`, delegating hit geometry to [`nearest_route_leg_hit`].
    #[must_use]
    pub fn pick_route_leg(
        &self,
        mode: EfbDisplayMode,
        at_px: [f32; 2],
        radius_px: f32,
    ) -> Option<RouteLegHit> {
        if self.plan.plan.fixes.len() < 2 {
            return None;
        }
        let spec = self.camera_spec(mode)?;
        let at = |lat: f64, lon: f64| sample_point_msl(&self.map, lat, lon);
        let ground = self.ground(&spec, &at);
        const SAMPLES: usize = 8;
        let mut polylines: Vec<Vec<Option<[f32; 2]>>> =
            Vec::with_capacity(self.plan.plan.fixes.len().saturating_sub(1));
        for pair in self.plan.plan.fixes.windows(2) {
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let mut d_lon = b.lon_deg - a.lon_deg;
            if d_lon > 180.0 {
                d_lon -= 360.0;
            } else if d_lon < -180.0 {
                d_lon += 360.0;
            }
            let geo: Vec<[f64; 2]> = (0..=SAMPLES)
                .map(|step| {
                    let frac = step as f64 / SAMPLES as f64;
                    [
                        a.lat_deg + (b.lat_deg - a.lat_deg) * frac,
                        a.lon_deg + d_lon * frac,
                    ]
                })
                .collect();
            polylines.push(screen_positions(
                (&spec, self.size_of(mode), self.pixel_ratio()),
                ground,
                &geo,
            ));
        }
        nearest_route_leg_hit(&polylines, at_px, radius_px)
    }

    fn set_geojson_value(
        &mut self,
        source_name: &str,
        document: serde_json::Value,
    ) -> Result<(), MapAdapterError> {
        self.map
            .set_geojson_source(source_name, document)
            .map_err(|source| MapAdapterError::GeoJsonSource {
                source_name: source_name.to_owned(),
                source,
            })
    }
}
