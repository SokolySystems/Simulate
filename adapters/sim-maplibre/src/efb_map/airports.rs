//! Shared FAA / ForeFlight airport symbology and sprite rendering for [`super::EfbMapSurface`],
//! reusing `flightdeck_map::navdata` identically across iPad EFB, desktop, and Web/WASM.

use std::sync::Arc;

use flightdeck_map::navdata::builtin_airports::{
    PickedAirport, builtin_airports_viewport_geojson, pick_nearest_builtin_airport,
};
use flightdeck_map::navdata::symbology::AeroChartStyle;
use flightdeck_map::render_aero_sprite_rgba;
use great_circle::{LatLon, Sphere};
use maplibre::{
    headless::map::HeadlessMap,
    io::source_client::{
        ImageProviderError, ImageRequest, ImageResolution, ProvideFuture, ProvidedImage,
        StyleImageProvider,
    },
    style::StyleImage,
};
use sim_scenery::AirportRecord;

use super::plan_style::AERO_POINTS_SOURCE;
use super::{EfbDisplayMode, EfbMapSurface};
use crate::ChartCameraSpec;

enum AeroSpriteProvider {
    Aerodrome,
    AirspaceTag,
}

impl StyleImageProvider for AeroSpriteProvider {
    fn generation(&self) -> String {
        match self {
            Self::Aerodrome => "flightdeck-map-aero-v1",
            Self::AirspaceTag => "flightdeck-map-airspace-tag-v1",
        }
        .to_owned()
    }

    fn provide(&self, request: ImageRequest) -> ProvideFuture<'_> {
        Box::pin(async move {
            let render = match self {
                Self::Aerodrome => render_aero_sprite_rgba,
                Self::AirspaceTag => super::airspace_tag::render,
            };
            let Some(rendered) = render(&request.id, request.pixel_ratio) else {
                return Ok(ImageResolution::Absent);
            };
            Ok::<ImageResolution, ImageProviderError>(ImageResolution::Image(ProvidedImage {
                image: StyleImage {
                    width: rendered.width,
                    height: rendered.height,
                    data: rendered.rgba,
                    pixel_ratio: rendered.pixel_ratio,
                    sdf: false,
                },
                anchor: Some([rendered.anchor_x, rendered.anchor_y]),
                sdf: false,
                stretch: None,
            }))
        })
    }
}

/// The two namespaces match the iPad style image callbacks.
pub(super) fn register_aero_sprite_provider(map: &HeadlessMap) {
    if let Some(providers) = map.image_providers() {
        providers.register("aero", Arc::new(AeroSpriteProvider::Aerodrome));
        providers.register("airspace_tag", Arc::new(AeroSpriteProvider::AirspaceTag));
    }
}

/// Cached viewport query state for the EFB aeronautical points GeoJSON source.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AirportOverlayState {
    pub(super) extra: Vec<AirportRecord>,
    pub(super) revision: u64,
    pub(super) last_query: Option<(i32, i32, i32, i32, i32, u64)>,
}

impl EfbMapSurface {
    /// Installs supplemental/ad-hoc [`AirportRecord`]s into the EFB airport overlay & picker.
    pub fn set_extra_airports(&mut self, airports: Vec<AirportRecord>) {
        if self.plan.airports.extra != airports {
            self.plan.airports.extra = airports;
            self.plan.airports.revision = self.plan.airports.revision.wrapping_add(1);
            self.plan.airports.last_query = None;
        }
    }

    /// Updates `AERO_POINTS_SOURCE` with zoom-decluttered `flightdeck-map` airport symbols and
    /// IAC true runways for `mode`'s current viewport when the quantized query changes.
    pub(super) fn sync_airports_for_view(&mut self, mode: EfbDisplayMode, spec: &ChartCameraSpec) {
        let bbox = self.padded_viewport_bbox(mode, spec);
        let zoom_bucket = (spec.zoom * 2.0).round() as i32;
        let step_deg = (0.35 / 2.0_f64.powf((spec.zoom - 5.0).max(0.0) * 0.35)).clamp(0.04, 2.0);
        let key = (
            (bbox.0 / step_deg).floor() as i32,
            (bbox.1 / step_deg).floor() as i32,
            (bbox.2 / step_deg).ceil() as i32,
            (bbox.3 / step_deg).ceil() as i32,
            zoom_bucket,
            self.plan.airports.revision,
        );
        if self.plan.airports.last_query == Some(key) {
            return;
        }
        let padded = (
            f64::from(key.0) * step_deg - step_deg,
            f64::from(key.1) * step_deg - step_deg,
            f64::from(key.2) * step_deg + step_deg,
            f64::from(key.3) * step_deg + step_deg,
        );
        let geojson = builtin_airports_viewport_geojson(
            padded,
            spec.zoom,
            &self.plan.airports.extra,
            AeroChartStyle::Base,
            false,
        );
        if self.set_geojson(AERO_POINTS_SOURCE, &geojson).is_ok() {
            self.plan.airports.last_query = Some(key);
        }
    }

    /// Picks the nearest visible airport to physical pixel `at_px` on `mode`'s view within `radius_px`.
    #[must_use]
    pub fn pick_airport(
        &self,
        mode: EfbDisplayMode,
        at_px: [f32; 2],
        radius_px: f32,
    ) -> Option<PickedAirport> {
        let [lat, lon] = self.screen_to_geodetic(mode, at_px)?;
        let spec = self.camera_spec(mode)?;
        let edge = self
            .screen_to_geodetic(mode, [at_px[0] + radius_px, at_px[1]])
            .or_else(|| self.screen_to_geodetic(mode, [at_px[0] - radius_px, at_px[1]]));
        let radius_m = match edge {
            Some([elat, elon]) => Sphere::EARTH
                .distance_m(LatLon::new(lat, lon), LatLon::new(elat, elon))
                .clamp(250.0, 250_000.0),
            None => {
                let cos_lat = lat.to_radians().cos().abs().max(0.15);
                let m_per_pt = (78_271.517 * cos_lat) / 2.0_f64.powf(spec.zoom);
                let logical_r = f64::from(radius_px) / self.pixel_ratio().max(0.5);
                (logical_r * m_per_pt).clamp(250.0, 250_000.0)
            }
        };
        pick_nearest_builtin_airport((lat, lon), radius_m, spec.zoom, &self.plan.airports.extra)
    }

    fn padded_viewport_bbox(
        &self,
        mode: EfbDisplayMode,
        spec: &ChartCameraSpec,
    ) -> (f64, f64, f64, f64) {
        let [w, h] = self.size_of(mode).map(|v| v as f32);
        let half_lat = (90.0 / 2.0_f64.powf(spec.zoom.max(1.0))).clamp(0.35, 65.0);
        let cos_lat = spec.center_lat_deg.to_radians().cos().abs().max(0.2);
        let half_lon = (half_lat / cos_lat).clamp(0.45, 179.0);
        let mut min_lat = (spec.center_lat_deg - half_lat).clamp(-89.9, 89.9);
        let mut max_lat = (spec.center_lat_deg + half_lat).clamp(-89.9, 89.9);
        let mut min_lon = (spec.center_lon_deg - half_lon).clamp(-180.0, 180.0);
        let mut max_lon = (spec.center_lon_deg + half_lon).clamp(-180.0, 180.0);
        for [fx, fy] in [[0.0_f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
            if let Some([lat, lon]) = self.screen_to_geodetic(mode, [w * fx, h * fy]) {
                min_lat = min_lat.min(lat);
                max_lat = max_lat.max(lat);
                if (lon - spec.center_lon_deg).abs() < 160.0 {
                    min_lon = min_lon.min(lon);
                    max_lon = max_lon.max(lon);
                }
            }
        }
        (
            min_lat.max(-89.9),
            min_lon.max(-180.0),
            max_lat.min(89.9),
            max_lon.min(180.0),
        )
    }
}
