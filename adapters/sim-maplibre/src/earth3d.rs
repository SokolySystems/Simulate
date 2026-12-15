//! Signed local buildings for the visual window. Only the regional vector
//! archive is addressable. Terrain, charts and aircraft stay with the host.

use earth3d_publish::library::{Library, OpenMap};
use maplibre::{
    context::MapContext,
    headless::environment::HeadlessEnvironment,
    io::source_client::{ByteRange, SourceFetchError},
    kernel::Kernel,
    plugin::{Plugin, PluginError},
    render::{
        Renderer,
        eye_covering::CurrentViewSlot,
        render_phase::{LayerItem, RenderPhase, TranslucentItem},
    },
    schedule::{RenderStageLabel, Schedule},
    style::{Style, StyleLayerId},
    tcs::world::World,
};
use serde_json::{Value, json};
use std::{path::Path, rc::Rc, sync::Arc};
use tokio::sync::Semaphore;

use crate::{MapAdapterError, google_3dtiles::SharedSlotFrames};

#[cfg(test)]
mod tests;

pub(crate) const PREFIX: &str = "https://earth3d.invalid/";
pub(crate) const LAYER: &str = "simulate-local-buildings";
const SOURCE: &str = "simulate-earth3d";
const MAX_RANGE: u64 = 8 << 20;

/// A pinned building snapshot. Reopen at a scenery switch to adopt a newer
/// signed revision without redirecting any range already in flight.
#[derive(Clone)]
pub struct EarthBuildings {
    map: Arc<OpenMap>,
    path: String,
    url: String,
    source: Value,
    layer: Value,
    reads: Arc<Semaphore>,
}

/// A missing, untrusted or incompatible local building installation.
#[derive(Debug, thiserror::Error)]
pub enum EarthBuildingsError {
    /// The configured publisher has no admitted offline subscription.
    #[error("cannot verify installed earth3d region")]
    Invalid(#[from] earth3d_publish::PublishError),
    /// The selected scope contains no standard signed vector buildings.
    #[error("no compatible vector building layer in {0}")]
    Missing(String),
}

impl EarthBuildings {
    /// Verify a Simulate subscription and pin its local MVT fallback. This
    /// performs no network access and does not change the installed selection.
    pub fn open_blocking(
        root: &Path,
        trust: &Path,
        region: &str,
    ) -> Result<Self, EarthBuildingsError> {
        let map = Library::new(root, trust).open_blocking("simulate", region)?;
        let docs = map.documents()?;
        let missing = || EarthBuildingsError::Missing(region.into());
        let path = docs
            .entry
            .urls
            .as_ref()
            .and_then(|urls| urls.pmtiles.as_deref())
            .and_then(|u| u.strip_prefix('.'))
            .ok_or_else(missing)?
            .to_owned();
        let kind = map.archive_for_path(&path).ok_or_else(missing)?;
        let manifest = map.verified().manifest();
        let buildings = manifest
            .vector_layers
            .iter()
            .find(|l| l.id == "buildings")
            .ok_or_else(missing)?;
        let profile = map.profile(kind).ok_or_else(missing)?;
        let zoom = buildings.maxzoom.min(profile.max_zoom).min(15);
        if manifest.attribution.chars().count() > 1024
            || zoom < buildings.minzoom
            || !map.has_vector_layer(kind, "buildings", zoom)
            || profile.max_tile_bytes.is_some_and(|n| n > MAX_RANGE)
        {
            return Err(missing());
        }
        let url = format!("{PREFIX}{}/buildings.pmtiles", map.verified().id());
        let source = json!({
            "type":"vector","tiles":[format!("pmtiles://{url}/{{z}}/{{x}}/{{y}}")],
            "minzoom":zoom,"maxzoom":zoom,"bounds":manifest.bounds,
            "attribution":manifest.attribution
        });
        let mut layer = docs
            .style
            .get("layers")
            .and_then(Value::as_array)
            .and_then(|layers| {
                layers.iter().find(|l| {
                    l.get("type").and_then(Value::as_str) == Some("fill-extrusion")
                        && l.get("source").and_then(Value::as_str) == Some("earth3d")
                        && l.get("source-layer").and_then(Value::as_str) == Some("buildings")
                })
            })
            .and_then(Value::as_object)
            .ok_or_else(missing)?
            .clone();
        layer.insert("source".into(), SOURCE.into());
        layer.insert("id".into(), LAYER.into());
        Ok(Self {
            map: Arc::new(map),
            path,
            url,
            source,
            layer: Value::Object(layer),
            reads: Arc::new(Semaphore::new(2)),
        })
    }

    /// Source credits for the window displaying this snapshot.
    pub fn attribution(&self) -> &str {
        &self.map.verified().manifest().attribution
    }

    /// Attach the building layer exclusively to the physical scene style.
    /// The truth renderer filters it by slot before each draw.
    pub fn apply(&self, style: &mut Style) -> Result<(), MapAdapterError> {
        let source = serde_json::from_value(self.source.clone())
            .map_err(|source| MapAdapterError::StyleParse { source })?;
        style
            .add_source(SOURCE, source)
            .map_err(|source| MapAdapterError::EarthStyle { source })?;
        style
            .add_layer(self.layer.clone(), None)
            .map_err(|source| MapAdapterError::EarthStyle { source })?;
        Ok(())
    }

    pub(crate) async fn range(
        &self,
        url: &str,
        range: ByteRange,
    ) -> Result<Vec<u8>, SourceFetchError> {
        let missing = || SourceFetchError::not_found(url);
        if self.url != url
            || !(1..=MAX_RANGE).contains(&range.length)
            || range.offset.checked_add(range.length).is_none()
        {
            return Err(missing());
        }
        let kind = self.map.archive_for_path(&self.path).ok_or_else(missing)?;
        let permit = self
            .reads
            .clone()
            .acquire_owned()
            .await
            .map_err(SourceFetchError::temporary)?;
        let worker = tokio::runtime::Handle::try_current().map_err(SourceFetchError::temporary)?;
        let map = self.map.clone();
        worker
            .spawn_blocking(move || {
                let _permit = permit;
                let mut bytes = vec![0; range.length as usize];
                map.read_range_blocking(kind, range.offset, &mut bytes)
                    .map(|()| bytes)
            })
            .await
            .map_err(SourceFetchError::temporary)?
            .map_err(|e| SourceFetchError::http_response(url, 416, e))
    }
}

pub(crate) struct WindowOnly(pub SharedSlotFrames);

impl Plugin<HeadlessEnvironment> for WindowOnly {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        _world: &mut World,
        _renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        let slots = self.0.clone();
        let layer = StyleLayerId::intern(LAYER);
        schedule.add_system_to_stage(
            RenderStageLabel::PhaseSort,
            move |ctx: &mut MapContext| {
                let eye = ctx
                    .world
                    .resources
                    .get::<CurrentViewSlot>()
                    .and_then(|v| v.0);
                let visible =
                    eye.is_some_and(|e| slots.try_borrow().is_ok_and(|s| s.contains_key(&e)));
                if !visible {
                    if let Some(phase) = ctx.world.resources.get_mut::<RenderPhase<LayerItem>>() {
                        phase.retain(|draw| draw.style_layer != layer);
                    }
                    if let Some(phase) = ctx
                        .world
                        .resources
                        .get_mut::<RenderPhase<TranslucentItem>>()
                    {
                        phase.retain(|draw| draw.style_layer != layer);
                    }
                }
                Ok(())
            },
        )?;
        Ok(())
    }
}

pub(crate) fn for_style(
    style: &Style,
    mut plugins: Vec<Box<dyn Plugin<HeadlessEnvironment>>>,
    slots: &SharedSlotFrames,
) -> Vec<Box<dyn Plugin<HeadlessEnvironment>>> {
    if style.layers.iter().any(|l| l.id == LAYER) {
        plugins.push(Box::new(WindowOnly(slots.clone())));
    }
    plugins
}
