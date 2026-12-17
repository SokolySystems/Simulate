//! The iPad archive and the browser range reader inspect the same MVT tile and vertical bands.

use super::geom::{lon_lat_to_tile, point_in_polygons};
use super::merge::merge_point_hits;
use super::{CommIndex, DecodedAirspaceFeature, InspectedAirspaceHit};

/// A geographic point for a NASR airspace inspection.
#[derive(Clone, Copy, Debug)]
pub struct AirspacePoint {
    lat_deg: f64,
    lon_deg: f64,
}

impl AirspacePoint {
    /// Creates an inspection point only for finite geographic coordinates.
    #[must_use]
    pub fn new(lat_deg: f64, lon_deg: f64) -> Option<Self> {
        ((-90.0..=90.0).contains(&lat_deg) && (-180.0..=180.0).contains(&lon_deg))
            .then_some(Self { lat_deg, lon_deg })
    }

    /// Covering tiles in (zoom, x, y) order, from the inspection zoom through the fallback parents.
    pub fn tiles(self, min_zoom: u8, max_zoom: u8) -> impl Iterator<Item = (u8, u32, u32)> {
        let start = max_zoom.min(min_zoom.max(8)).min(20);
        (min_zoom..=start).rev().map(move |z| {
            let (x, y) = lon_lat_to_tile(self.lon_deg, self.lat_deg, z);
            (z, x, y)
        })
    }

    /// Resolves the containing sectors from a decoded tile, without the separate regional overlays.
    #[must_use]
    pub fn nasr_hits(self, features: &[DecodedAirspaceFeature]) -> Vec<InspectedAirspaceHit> {
        self.merged_hits(features, None, Vec::new())
    }

    pub(super) fn merged_hits(
        self,
        features: &[DecodedAirspaceFeature],
        comms: Option<&CommIndex>,
        regions: Vec<InspectedAirspaceHit>,
    ) -> Vec<InspectedAirspaceHit> {
        let Self { lat_deg, lon_deg } = self;
        let containing: Vec<&DecodedAirspaceFeature> = features
            .iter()
            .filter(|feat| point_in_polygons(&feat.volume.polygons, lat_deg, lon_deg))
            .collect();
        let mut hits = merge_point_hits(&containing, (lat_deg, lon_deg), comms);
        for extra in regions {
            if !hits.iter().any(|h| h.airspace_key == extra.airspace_key) {
                hits.push(extra);
            }
        }
        hits.sort_by(|a, b| {
            a.is_enroute_blanket
                .cmp(&b.is_enroute_blanket)
                .then_with(|| point_display_tier(a).cmp(&point_display_tier(b)))
                .then_with(|| a.lower_ft.cmp(&b.lower_ft))
                .then_with(|| a.upper_ft.cmp(&b.upper_ft))
                .then_with(|| a.name.cmp(&b.name))
        });
        hits
    }
}

fn point_display_tier(hit: &InspectedAirspaceHit) -> u8 {
    match hit.class_code.as_str() {
        "ARTCC" if hit.local_type == "ARTCC_HIGH" => 2,
        "FIR" | "ARTCC" => 1,
        "UIR" => 2,
        _ => 0,
    }
}
