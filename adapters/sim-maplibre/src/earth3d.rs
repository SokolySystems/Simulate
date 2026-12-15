//! Signed local buildings for the visual window. Only the regional vector
//! archive is addressable. Terrain, charts and aircraft stay with the host.

use earth3d_maplibre::{CityLight, EMISSION, Facades, STREETS};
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
const CURBS: &str = "simulate-local-curbs";
const LIGHTS: &str = "simulate-local-lights";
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
    windows: bool,
    curbs: bool,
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
        let windows = layer.get("id").and_then(Value::as_str) == Some("buildings")
            && buildings.fields.iter().any(|f| f.name == "window_v1")
            && apply_opaque_windows(&mut layer);
        let curbs = layer
            .get("layout")
            .and_then(|v| v.get("visibility"))
            .and_then(Value::as_str)
            != Some("none")
            && map.has_vector_layer(kind, "street_lights", zoom);
        layer.insert("source".into(), SOURCE.into());
        layer.insert("id".into(), LAYER.into());
        Ok(Self {
            map: Arc::new(map),
            path,
            url,
            source,
            layer: Value::Object(layer),
            windows,
            curbs,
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
        if self.curbs {
            style
                .add_layer(
                    json!({
                        "id":CURBS,"source":SOURCE,"source-layer":"street_lights","type":"circle",
                        "paint":{
                            "circle-color":["match",["get","class"],"arterial","#ffe5b4","#ffb36d"],
                            "circle-radius":2.0,
                            "circle-pitch-alignment":"viewport","circle-pitch-scale":"viewport"
                        }
                    }),
                    None,
                )
                .map_err(|source| MapAdapterError::EarthStyle { source })?;
        }
        if self.windows || self.curbs {
            style.set_global_state(
                LIGHTS,
                json!([
                    self.map.verified().manifest().bounds,
                    self.windows,
                    self.curbs
                ]),
            );
        }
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

// The window shader uses color alpha as metadata. Translucent and
// third-party layers must keep their original material.
fn apply_opaque_windows(layer: &mut serde_json::Map<String, Value>) -> bool {
    let Some(paint) = layer.get_mut("paint").and_then(Value::as_object_mut) else {
        return false;
    };
    if paint.get("fill-extrusion-opacity").and_then(Value::as_f64) != Some(1.) {
        return false;
    }
    paint.insert("fill-extrusion-color".into(), earth3d_maplibre::paint());
    true
}

struct WindowOnly(SharedSlotFrames);
#[derive(Clone)]
struct SkyLights(SharedSlotFrames);

pub(crate) fn emits(world: &World, slot: crate::ViewSlotId) -> bool {
    world
        .resources
        .get::<SkyLights>()
        .is_some_and(|lights| lights.0.try_borrow().is_ok_and(|s| s.contains_key(&slot)))
}

impl Plugin<HeadlessEnvironment> for SkyLights {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        _renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(self.clone());
        let slots = self.0.clone();
        let mut last = None;
        schedule.add_system_to_stage(RenderStageLabel::Queue, move |ctx: &mut MapContext| {
            let Some(eye) = ctx
                .world
                .resources
                .get::<CurrentViewSlot>()
                .and_then(|v| v.0)
            else {
                return Ok(());
            };
            let Some(up) = slots
                .try_borrow()
                .ok()
                .and_then(|s| s.get(&eye).map(|v| v.sun_enu.z))
            else {
                return Ok(());
            };
            let sky = maplibre::celestial::lighting(&ctx.world);
            let [_, [lo, hi, _, _]] = sky.daylight_uniforms();
            let elevation = if sky.sun.is_some() {
                up.clamp(-1., 1.).asin().to_degrees()
            } else {
                f64::NAN
            };
            let light = CityLight::at_elevation(
                elevation,
                f64::from(lo).asin().to_degrees(),
                f64::from(hi).asin().to_degrees(),
            );
            let gains = (light.emission, light.streets);
            if last != Some(gains) {
                ctx.style.set_global_state(EMISSION, json!(light.emission));
                ctx.style.set_global_state(STREETS, json!(light.streets));
                last = Some(gains);
            }
            Ok(())
        })?;
        Ok(())
    }
}

impl Plugin<HeadlessEnvironment> for WindowOnly {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        _world: &mut World,
        _renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        let slots = self.0.clone();
        let layers = [LAYER, CURBS].map(StyleLayerId::intern);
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
                        phase.retain(|draw| !layers.contains(&draw.style_layer));
                    }
                    if let Some(phase) = ctx
                        .world
                        .resources
                        .get_mut::<RenderPhase<TranslucentItem>>()
                    {
                        phase.retain(|draw| !layers.contains(&draw.style_layer));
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
        if let Ok((bounds, windows, curbs)) =
            serde_json::from_value::<([f64; 4], bool, bool)>(style.global_state_value(LIGHTS))
        {
            let mut lights = Facades::new(bounds).with_emission_mask();
            if windows {
                lights = lights.with_vector(LAYER);
            }
            if curbs {
                lights = lights.with_curbs(CURBS);
            }
            plugins.push(Box::new(SkyLights(slots.clone())));
            plugins.push(Box::new(lights));
        }
        plugins.push(Box::new(WindowOnly(slots.clone())));
    }
    plugins
}
