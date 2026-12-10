//! Projection and per-slot uniform buffer packing for OSM water tiles.

use std::collections::BTreeMap;

use glam::{DMat3, DMat4, DVec3};
use maplibre::render::upload_queue::UploadQueue;
use sim_geo::Geodetic;

use crate::{
    ConformalFrameStamp, clip_from_anchor_enu,
    pose::{sphere_enu_basis, unit_sphere_from_geodetic},
};

use super::super::{
    SlotWaterFrame, WaterAtmosphereColors, WaterWeatherParams,
    manager::DrawnWaterTile,
    triangulate::{DecodedWaterTile, WaterVertex},
};
use super::{
    DRAW_BYTES, DRAW_STRIDE, GpuWaterTile, SlotWaterGpu, WATER_CUTOUT_HEIGHT_M, WaterDrawCmd,
    WaterDrawUniform,
};

pub(super) fn upload_water_tile(
    device: &wgpu::Device,
    queue: &UploadQueue,
    decoded: &DecodedWaterTile,
) -> Option<GpuWaterTile> {
    let count = u32::try_from(decoded.indices.len()).ok()?;
    if count == 0 || decoded.vertices.is_empty() {
        return None;
    }
    let make_vi = |v_lbl, i_lbl, verts: &[WaterVertex], idx: &[u32]| {
        let vb = queue.create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some(v_lbl),
                contents: bytemuck::cast_slice(verts),
                usage: wgpu::BufferUsages::VERTEX,
            },
        );
        let ib = queue.create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some(i_lbl),
                contents: bytemuck::cast_slice(idx),
                usage: wgpu::BufferUsages::INDEX,
            },
        );
        (vb, ib)
    };
    let (vertices, indices) = make_vi(
        "osm water vertices",
        "osm water indices",
        &decoded.vertices,
        &decoded.indices,
    );
    let bridge_count = u32::try_from(decoded.bridge_indices.len())
        .ok()
        .filter(|&c| c > 0 && !decoded.bridge_vertices.is_empty())
        .unwrap_or(0);
    let (bridge_vertices, bridge_indices) = if bridge_count > 0 {
        let (vb, ib) = make_vi(
            "osm bridge stencil vertices",
            "osm bridge stencil indices",
            &decoded.bridge_vertices,
            &decoded.bridge_indices,
        );
        (Some(vb), Some(ib))
    } else {
        (None, None)
    };
    Some(GpuWaterTile {
        vertices,
        indices,
        count,
        bridge_vertices,
        bridge_indices,
        bridge_count,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pack_slot_draws(
    slot_gpu: &mut SlotWaterGpu,
    drawn: &[DrawnWaterTile],
    proj: &WaterProjection,
    frame: &SlotWaterFrame,
    atmo: WaterAtmosphereColors,
    weather: WaterWeatherParams,
    cutout_active: bool,
    surface_height_m: f64,
    tile_dem_msl: &BTreeMap<u64, f64>,
) -> usize {
    let shared = SharedUniformEnv::from_frame(frame, atmo, weather);
    let mut draw_idx = 0_usize;
    for tile in drawn {
        let dem_msl = tile_dem_msl.get(&tile.gpu_id).copied().unwrap_or(0.0);
        let is_inland = dem_msl > 3.0;
        let tile_height_m = if is_inland {
            dem_msl + 0.45
        } else {
            surface_height_m
        };
        let Some((clip_surf, enu_surf)) = proj.tile_transforms(tile.anchor_geo, tile_height_m)
        else {
            continue;
        };
        let Some((clip_cut, enu_cut)) =
            proj.tile_transforms(tile.anchor_geo, WATER_CUTOUT_HEIGHT_M)
        else {
            continue;
        };
        let cutout_offset = if cutout_active && !is_inland {
            let Some(off) = write_uniform(
                &mut slot_gpu.scratch_uniforms,
                draw_idx,
                shared.to_uniform(clip_cut, enu_cut, 0.0),
            ) else {
                break;
            };
            draw_idx = draw_idx.wrapping_add(1);
            Some(off)
        } else {
            None
        };
        let inland_flag = if is_inland { 1.0 } else { 0.0 };
        let Some(surface_offset) = write_uniform(
            &mut slot_gpu.scratch_uniforms,
            draw_idx,
            shared.to_uniform(clip_surf, enu_surf, inland_flag),
        ) else {
            break;
        };
        draw_idx = draw_idx.wrapping_add(1);
        slot_gpu.commands.push(WaterDrawCmd {
            gpu_id: tile.gpu_id,
            cutout_offset,
            surface_offset,
        });
    }
    draw_idx
}

#[derive(Clone, Copy)]
struct SharedUniformEnv {
    sun: [f32; 4],
    moon: [f32; 4],
    sky_zenith: [f32; 4],
    sky_horizon: [f32; 4],
    sun_color: [f32; 4],
    weather: [f32; 4],
    water_opt: [f32; 4],
}

impl SharedUniformEnv {
    fn from_frame(
        frame: &SlotWaterFrame,
        atmo: WaterAtmosphereColors,
        weather: WaterWeatherParams,
    ) -> Self {
        const WAVE_WRAP_M: f64 = 16_384.0;
        let moon_vec = frame.moon_enu.unwrap_or(DVec3::NEG_Z);
        let r_earth = frame.stamp.render_body.radius_meters;
        let lat_rad = frame.stamp.anchor.lat_deg.to_radians();
        let lon_rad = frame.stamp.anchor.lon_deg.to_radians();
        let merc_y = (lat_rad * 0.5 + std::f64::consts::FRAC_PI_4)
            .clamp(1e-5, std::f64::consts::FRAC_PI_2 - 1e-5)
            .tan()
            .ln();
        let anchor_merc_x = (r_earth * lon_rad).rem_euclid(WAVE_WRAP_M) as f32;
        let anchor_merc_y = (r_earth * merc_y).rem_euclid(WAVE_WRAP_M) as f32;
        let inv_cos_lat = (1.0 / lat_rad.cos().abs().max(0.15)) as f32;
        Self {
            sun: [
                frame.sun_enu.x as f32,
                frame.sun_enu.y as f32,
                frame.sun_enu.z as f32,
                frame.daylight,
            ],
            moon: [
                moon_vec.x as f32,
                moon_vec.y as f32,
                moon_vec.z as f32,
                atmo.moon_visibility,
            ],
            sky_zenith: [
                atmo.zenith_rgb[0],
                atmo.zenith_rgb[1],
                atmo.zenith_rgb[2],
                frame.elapsed_s,
            ],
            sky_horizon: [
                atmo.horizon_rgb[0],
                atmo.horizon_rgb[1],
                atmo.horizon_rgb[2],
                atmo.extinction_per_m,
            ],
            sun_color: [
                atmo.sun_rgb[0],
                atmo.sun_rgb[1],
                atmo.sun_rgb[2],
                frame.sun_visible_fraction.clamp(0.0, 1.0),
            ],
            weather: [
                weather.wind_speed_m_s,
                weather.wind_from_deg,
                weather.cloud_cover,
                weather.chop_scale,
            ],
            water_opt: [weather.turbidity, anchor_merc_x, anchor_merc_y, inv_cos_lat],
        }
    }
    fn to_uniform(
        self,
        clip_from_tile: glam::Mat4,
        enu_from_tile: glam::Mat4,
        is_inland: f32,
    ) -> WaterDrawUniform {
        WaterDrawUniform {
            clip_from_tile: clip_from_tile.to_cols_array_2d(),
            enu_from_tile: enu_from_tile.to_cols_array_2d(),
            sun: self.sun,
            moon: self.moon,
            sky_zenith: self.sky_zenith,
            sky_horizon: self.sky_horizon,
            sun_color: [
                self.sun_color[0],
                self.sun_color[1],
                self.sun_color[2],
                is_inland,
            ],
            weather: self.weather,
            water_opt: self.water_opt,
        }
    }
}

fn write_uniform(scratch: &mut [u8], draw_idx: usize, uniform: WaterDrawUniform) -> Option<u32> {
    let byte_offset = draw_idx.saturating_mul(DRAW_STRIDE as usize);
    let dst = scratch.get_mut(byte_offset..byte_offset.saturating_add(DRAW_BYTES))?;
    dst.copy_from_slice(bytemuck::bytes_of(&uniform));
    u32::try_from(byte_offset).ok()
}

pub(super) struct WaterProjection {
    clip_from_anchor: DMat4,
    anchor_from_globe: DMat3,
    anchor_u: DVec3,
    r_anchor: f64,
    body_radius_m: f64,
}

impl WaterProjection {
    pub(super) fn from_stamp(stamp: &ConformalFrameStamp) -> Option<Self> {
        let body_radius_m = stamp.render_body.radius_meters;
        if !body_radius_m.is_finite() || body_radius_m <= 0.0 {
            return None;
        }
        let [ae, an, au] = sphere_enu_basis(stamp.anchor.lat_deg, stamp.anchor.lon_deg);
        let anchor_from_globe = DMat3::from_cols(ae, an, au).transpose();
        let anchor_geo = Geodetic::from_degrees(
            stamp.anchor.lat_deg,
            stamp.anchor.lon_deg,
            stamp.anchor.altitude_msl_m,
        );
        let anchor_u = unit_sphere_from_geodetic(&anchor_geo);
        Some(Self {
            clip_from_anchor: clip_from_anchor_enu(stamp),
            anchor_from_globe,
            anchor_u,
            r_anchor: body_radius_m + stamp.anchor.altitude_msl_m,
            body_radius_m,
        })
    }

    fn tile_transforms(
        &self,
        anchor_geo: Geodetic,
        height_msl_m: f64,
    ) -> Option<(glam::Mat4, glam::Mat4)> {
        let point_u = unit_sphere_from_geodetic(&anchor_geo);
        if self.anchor_u.dot(point_u) <= 0.0 {
            return None;
        }
        let r_point = self.body_radius_m + height_msl_m;
        let delta_globe = point_u * r_point - self.anchor_u * self.r_anchor;
        let pos_anchor_enu = self.anchor_from_globe * delta_globe;
        let [pe, pn, pu] = sphere_enu_basis(anchor_geo.lat_deg(), anchor_geo.lon_deg());
        let tile_to_anchor_rot = self.anchor_from_globe * DMat3::from_cols(pe, pn, pu);
        let enu_from_tile =
            DMat4::from_translation(pos_anchor_enu) * DMat4::from_mat3(tile_to_anchor_rot);
        let clip_from_tile = self.clip_from_anchor * enu_from_tile;
        Some((clip_from_tile.as_mat4(), enu_from_tile.as_mat4()))
    }
}
