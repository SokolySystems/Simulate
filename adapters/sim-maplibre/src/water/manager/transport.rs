//! Async TileJSON/MVT water transport and visible `z=13` tile selection.

use std::collections::BTreeSet;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver, Sender};
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};

use glam::{DMat4, DVec3};
use maplibre::io::{resource_loader::SharedLoader, source_client::HttpClient, tile_json::TileJson};
use sim_geo::Geodetic;

use crate::{
    SharedMapRuntime,
    pose::{sphere_enu_basis, unit_sphere_from_geodetic},
};

use super::super::{
    mask::WATER_TILE_ZOOM,
    mvt::decode_mvt_water_tile,
    triangulate::{DecodedWaterTile, build_water_tile_mesh, earth_radius_m, tile_uv_to_geodetic},
};

const WATER_RADIUS_M: f64 = 34_000.0;

pub(super) struct WaterTilePayload {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) decoded: Option<DecodedWaterTile>,
    pub(super) raw_mask: [u64; 64],
    pub(super) failed: bool,
}

pub(super) enum WaterEvent {
    TileJson {
        generation: u64,
        result: Result<String, String>,
    },
    VectorTile {
        generation: u64,
        payload: Box<WaterTilePayload>,
    },
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct EventChannel {
    tx: Sender<WaterEvent>,
    rx: Receiver<WaterEvent>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub(super) struct EventChannel {
    queue: Rc<RefCell<Vec<WaterEvent>>>,
}

impl EventChannel {
    pub(super) fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = mpsc::channel();
            Self { tx, rx }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self {
                queue: Rc::new(RefCell::new(Vec::new())),
            }
        }
    }

    pub(super) fn drain(&self) -> Vec<WaterEvent> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut out = Vec::new();
            while let Ok(ev) = self.rx.try_recv() {
                out.push(ev);
            }
            out
        }
        #[cfg(target_arch = "wasm32")]
        {
            std::mem::take(&mut *self.queue.borrow_mut())
        }
    }
}

pub(super) fn parse_tilejson_template(bytes: &[u8]) -> Option<String> {
    let tj = TileJson::from_json_slice(bytes).ok()?;
    tj.tiles.into_iter().next()
}

pub(super) fn visible_water_tiles(stamp: &crate::ConformalFrameStamp) -> Vec<(f64, u32, u32)> {
    let radius = stamp.render_body.radius_meters;
    if !radius.is_finite() || radius <= 0.0 {
        return Vec::new();
    }
    let cos_lat = stamp.anchor.lat_deg.to_radians().cos().abs().max(0.1);
    let d_lat_deg = (WATER_RADIUS_M / radius).to_degrees();
    let d_lon_deg = (WATER_RADIUS_M / (radius * cos_lat)).to_degrees();
    let (tx0, ty1) = slippy_xy(
        stamp.anchor.lat_deg - d_lat_deg,
        stamp.anchor.lon_deg - d_lon_deg,
    );
    let (tx1, ty0) = slippy_xy(
        stamp.anchor.lat_deg + d_lat_deg,
        stamp.anchor.lon_deg + d_lon_deg,
    );
    let n_tiles = 1_u32 << WATER_TILE_ZOOM;

    let [ae, an, _au] = sphere_enu_basis(stamp.anchor.lat_deg, stamp.anchor.lon_deg);
    let anchor_u = unit_sphere_from_geodetic(&Geodetic::from_degrees(
        stamp.anchor.lat_deg,
        stamp.anchor.lon_deg,
        0.0,
    ));
    let view_cols: &[[f64; 4]; 4] = stamp.external_view.view.as_ref();
    let view = DMat4::from_cols_array_2d(view_cols);
    let fwd_enu = (-view.row(2).truncate()).normalize_or(DVec3::Y);
    let fwd_horz = DVec3::new(fwd_enu.x, fwd_enu.y, 0.0).normalize_or(DVec3::Y);

    let y_min = ty0.min(ty1);
    let y_max = ty0.max(ty1);
    let x_span = if tx1 >= tx0 {
        tx1.saturating_sub(tx0)
    } else {
        n_tiles.saturating_sub(tx0).saturating_add(tx1)
    };
    if x_span > 26 || y_max.saturating_sub(y_min) > 26 {
        return Vec::new();
    }

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for ty in y_min..=y_max {
        for step in 0..=x_span {
            let tx = tx0.wrapping_add(step) % n_tiles;
            if !seen.insert((tx, ty)) {
                continue;
            }
            let center_geo = tile_uv_to_geodetic(WATER_TILE_ZOOM, tx, ty, 0.5, 0.5);
            let center_u = unit_sphere_from_geodetic(&center_geo);
            let delta = (center_u - anchor_u) * radius;
            let e = delta.dot(ae);
            let n = delta.dot(an);
            let dist_sq = e * e + n * n;
            if dist_sq > WATER_RADIUS_M * WATER_RADIUS_M {
                continue;
            }
            let along = e * fwd_horz.x + n * fwd_horz.y;
            if along < -5_500.0 && dist_sq > 5_500.0 * 5_500.0 {
                continue;
            }
            out.push((dist_sq, tx, ty));
        }
    }
    out
}

fn slippy_xy(lat_deg: f64, lon_deg: f64) -> (u32, u32) {
    let n = f64::from(1_u32 << WATER_TILE_ZOOM);
    let lat = lat_deg.clamp(-85.051_128, 85.051_128).to_radians();
    let lon_wrapped = (lon_deg + 180.0).rem_euclid(360.0);
    let x = (lon_wrapped / 360.0 * n).floor().clamp(0.0, n - 1.0) as u32;
    let y = ((1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) * 0.5 * n)
        .floor()
        .clamp(0.0, n - 1.0) as u32;
    (x, y)
}

pub(super) fn spawn_tilejson_fetch(
    runtime: &SharedMapRuntime,
    channel: &EventChannel,
    generation: u64,
    loader: SharedLoader,
    url: String,
) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tx = channel.tx.clone();
        runtime.spawn_detached(async move {
            let result = match loader.fetch(&url).await {
                Ok(bytes) => {
                    let _cached = crate::cache_tile_json(&url, &bytes);
                    parse_tilejson_template(&bytes)
                        .ok_or_else(|| "no vector tile template in TileJSON".to_owned())
                }
                Err(err) => Err(err.to_string()),
            };
            let _sent = tx.send(WaterEvent::TileJson { generation, result });
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = runtime;
        let queue = Rc::clone(&channel.queue);
        wasm_bindgen_futures::spawn_local(async move {
            let result = match loader.fetch(&url).await {
                Ok(bytes) => {
                    let _cached = crate::cache_tile_json(&url, &bytes);
                    parse_tilejson_template(&bytes)
                        .ok_or_else(|| "no vector tile template in TileJSON".to_owned())
                }
                Err(err) => Err(err.to_string()),
            };
            queue
                .borrow_mut()
                .push(WaterEvent::TileJson { generation, result });
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_tile_fetch(
    runtime: &SharedMapRuntime,
    channel: &EventChannel,
    generation: u64,
    loader: SharedLoader,
    url: String,
    tx_coord: u32,
    ty_coord: u32,
    radius_m: f64,
) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tx = channel.tx.clone();
        runtime.spawn_detached(async move {
            let fetched = loader.fetch(&url).await.ok();
            let event = tokio::task::spawn_blocking(move || {
                decode_water_event(generation, tx_coord, ty_coord, radius_m, fetched)
            })
            .await
            .unwrap_or_else(|_| failed_water_event(generation, tx_coord, ty_coord));
            let _sent = tx.send(event);
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = runtime;
        let queue = Rc::clone(&channel.queue);
        wasm_bindgen_futures::spawn_local(async move {
            let fetched = loader.fetch(&url).await.ok();
            queue.borrow_mut().push(decode_water_event(
                generation, tx_coord, ty_coord, radius_m, fetched,
            ));
        });
    }
}

fn failed_water_event(generation: u64, x: u32, y: u32) -> WaterEvent {
    WaterEvent::VectorTile {
        generation,
        payload: Box::new(WaterTilePayload {
            x,
            y,
            decoded: None,
            raw_mask: [0; 64],
            failed: true,
        }),
    }
}

fn decode_water_event(
    generation: u64,
    x: u32,
    y: u32,
    radius_m: f64,
    bytes: Option<Vec<u8>>,
) -> WaterEvent {
    let Some(raw) = bytes else {
        return failed_water_event(generation, x, y);
    };
    let tile = decode_mvt_water_tile(&raw);
    let r = if radius_m > 0.0 {
        radius_m
    } else {
        earth_radius_m()
    };
    let decoded = (!tile.polygons.is_empty())
        .then(|| build_water_tile_mesh(WATER_TILE_ZOOM, x, y, &tile.polygons, &tile.bridges, r))
        .flatten();
    let raw_mask = decoded.as_ref().map_or([0; 64], |d| d.mask_64);
    WaterEvent::VectorTile {
        generation,
        payload: Box::new(WaterTilePayload {
            x,
            y,
            decoded,
            raw_mask,
            failed: false,
        }),
    }
}
