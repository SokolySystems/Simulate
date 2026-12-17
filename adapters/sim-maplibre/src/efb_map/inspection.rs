//! Inspect the PMTiles source with the same point query as the iPad, independent of camera zoom.

use std::sync::{Arc, mpsc};

use flightdeck_map::airspace::{pmtiles::decode_mvt_airspace_features, query::AirspacePoint};
use maplibre::io::{resource_loader::SharedLoader, source_client::HttpClient};

use super::EfbMapSurface;
use crate::{MapAdapterError, SceneryEndpoints};

const EMPTY: &str = r#"{"type":"FeatureCollection","features":[]}"#;

#[derive(Clone)]
struct Archive {
    template: String,
    min_zoom: u8,
    max_zoom: u8,
}

impl Archive {
    async fn outlines(&self, loader: &SharedLoader, point: AirspacePoint) -> Vec<String> {
        for (z, x, y) in point.tiles(self.min_zoom, self.max_zoom) {
            let url = self
                .template
                .replace("{z}", &z.to_string())
                .replace("{x}", &x.to_string())
                .replace("{y}", &y.to_string());
            let bytes = match loader.fetch(&url).await {
                Ok(bytes) => bytes,
                Err(error) if error.is_not_found() => continue,
                Err(error) => {
                    tracing::warn!(z, x, y, ?error, "Could not fetch the NASR inspection tile");
                    break;
                }
            };
            let features = match decode_mvt_airspace_features(&bytes, z, x, y) {
                Ok(features) if features.is_empty() => continue,
                Ok(features) => features,
                Err(error) => {
                    tracing::warn!(z, x, y, %error, "Invalid NASR inspection tile");
                    break;
                }
            };
            return point
                .nasr_hits(&features)
                .into_iter()
                .filter(|hit| !hit.is_enroute_blanket && hit.class_code != "G")
                .map(|hit| hit.outline_geojson)
                .collect();
        }
        Vec::new()
    }
}

enum Pending {
    Clear,
    Reading(mpsc::Receiver<Vec<String>>),
}

pub(super) struct Inspection {
    archive: Archive,
    pending: Option<Pending>,
    displayed: Option<Arc<str>>,
}

impl Inspection {
    pub(super) fn new(endpoints: &SceneryEndpoints) -> Option<Self> {
        let source = endpoints.nasr_airspace.as_ref()?;
        let template = source
            .get("tiles")?
            .as_array()?
            .first()?
            .as_str()?
            .to_owned();
        let zoom = |key: &str| u8::try_from(source.get(key)?.as_u64()?).ok();
        Some(Self {
            archive: Archive {
                template,
                min_zoom: zoom("minzoom")?,
                max_zoom: zoom("maxzoom")?,
            },
            pending: None,
            displayed: None,
        })
    }

    fn poll(&mut self) -> Option<Arc<str>> {
        let outlines = match self.pending.as_ref()? {
            Pending::Clear => Vec::new(),
            Pending::Reading(rx) => match rx.try_recv() {
                Ok(outlines) => outlines,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
            },
        };
        self.pending = None;
        let picked = next_outline(self.displayed.as_deref(), outlines);
        if self.displayed == picked {
            return None;
        }
        self.displayed.clone_from(&picked);
        Some(picked.unwrap_or_else(|| Arc::from(EMPTY)))
    }
}

// A second tap on a stacked sector advances to the next distinct band, then clears.
fn next_outline(current: Option<&str>, outlines: Vec<String>) -> Option<Arc<str>> {
    let next = current
        .and_then(|active| outlines.iter().position(|s| s == active))
        .map_or(0, |i| i.saturating_add(1));
    outlines.into_iter().nth(next).map(Arc::<str>::from)
}

impl EfbMapSurface {
    /// Inspects a map position in degrees. A route pick or a point off the globe clears inspection.
    pub fn request_airspace_inspection(&mut self, location: Option<[f64; 2]>) {
        let point = location
            .filter(|_| self.layers.airspace)
            .and_then(|[lat, lon]| AirspacePoint::new(lat, lon));
        let Some(state) = &mut self.inspection else {
            return;
        };
        let (Some(point), Some(loader)) = (point, self.runtime.shared_assets().loader().cloned())
        else {
            state.pending = Some(Pending::Clear);
            return;
        };
        // Replacing the receiver prevents a slower request from restoring an obsolete selection.
        let (tx, rx) = mpsc::channel();
        state.pending = Some(Pending::Reading(rx));
        let archive = state.archive.clone();
        let read = async move {
            tx.send(archive.outlines(&loader, point).await).ok();
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(read);
        #[cfg(not(target_arch = "wasm32"))]
        self.runtime.spawn_detached(read);
    }

    /// Applies a completed sector query without blocking map rendering.
    pub fn poll_airspace_inspection(&mut self) -> Result<bool, MapAdapterError> {
        let Some(geojson) = self.inspection.as_mut().and_then(Inspection::poll) else {
            return Ok(false);
        };
        self.set_airspace_geojson(&geojson)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
