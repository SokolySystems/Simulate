//! Uniform packing for [`super::WeatherSlotFrame`] (`188` `f32` values = `752` bytes).

use glam::Mat4;
use sim_render::WeatherRenderFrame;

/// Bytes of the WGSL `WeatherUniform` block (`188` `f32` values, 16-byte aligned).
pub(crate) const WEATHER_UNIFORM_BYTES: usize = 752;

/// Inputs that vary per rendered view slot when packing `WeatherUniform`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotUniformInputs {
    pub(crate) camera_msl_m: f32,
    pub(crate) clip_from_enu: Mat4,
    pub(crate) inv_view_proj: Mat4,
    pub(crate) enu_from_cam: Mat4,
    pub(crate) body_from_enu: Mat4,
    pub(crate) sun_enu: [f32; 3],
    pub(crate) daylight: f32,
    pub(crate) near_m: f32,
    pub(crate) night_factor: f32,
    pub(crate) viewport_px: [f32; 2],
}

fn pack_cloud_rows(w: &WeatherRenderFrame) -> [[f32; 4]; 8] {
    let mut rows = [[0.0_f32; 4]; 8];
    for (idx, layer) in w.clouds.iter().take(4).enumerate() {
        let base_idx = idx.saturating_mul(2);
        if let Some(row0) = rows.get_mut(base_idx) {
            *row0 = [
                layer.base_m,
                layer.top_m,
                layer.coverage,
                layer.density_kg_m3,
            ];
        }
        if let Some(row1) = rows.get_mut(base_idx.saturating_add(1)) {
            *row1 = [
                layer.kind as f32,
                layer.phase_offset_m[0],
                layer.phase_offset_m[1],
                0.0,
            ];
        }
    }
    rows
}

fn pack_storm_rows(w: &WeatherRenderFrame) -> [[f32; 4]; 6] {
    let mut rows = [[0.0_f32; 4]; 6];
    for (idx, st) in w.storms.iter().take(2).enumerate() {
        let base_idx = idx.saturating_mul(3);
        if let Some(r0) = rows.get_mut(base_idx) {
            *r0 = [st.center_en_m[0], st.center_en_m[1], st.base_m, st.top_m];
        }
        if let Some(r1) = rows.get_mut(base_idx.saturating_add(1)) {
            *r1 = [
                st.core_radius_m,
                st.anvil_radius_m,
                st.precip_shaft_intensity,
                st.lightning_glow,
            ];
        }
        if let Some(r2) = rows.get_mut(base_idx.saturating_add(2)) {
            *r2 = [st.anvil_dir_en[0], st.anvil_dir_en[1], 0.0, 0.0];
        }
    }
    rows
}

fn pack_scalars(w: &WeatherRenderFrame, slot: &SlotUniformInputs) -> [[f32; 4]; 12] {
    let ws = &w.windshield;
    let eq = &ws.equipment;
    let bool_f = |b: bool| if b { 1.0 } else { 0.0 };
    [
        [
            slot.camera_msl_m,
            w.sim_time_s,
            w.cloud_count.min(4) as f32,
            w.airspeed_m_s,
        ],
        [
            slot.sun_enu[0],
            slot.sun_enu[1],
            slot.sun_enu[2],
            slot.daylight,
        ],
        [
            w.fog_color_linear[0],
            w.fog_color_linear[1],
            w.fog_color_linear[2],
            w.visibility_m,
        ],
        [
            w.precip_kind as f32,
            w.precip_rate_mm_h,
            w.in_cloud_fraction,
            w.overcast_ambient_dim,
        ],
        [
            w.wind_relative_camera_m_s[0],
            w.wind_relative_camera_m_s[1],
            w.wind_relative_camera_m_s[2],
            w.lightning_flash,
        ],
        [
            ws.wetness.max(w.windshield_wetness),
            ws.rime_frost.max(w.windshield_frost),
            w.aerosol_optical_depth,
            bool_f(w.is_cockpit_view),
        ],
        [
            ws.glaze_ice,
            ws.defrost_progress,
            ws.propwash_m_s,
            ws.glass_cutoff_m,
        ],
        [
            ws.wiper_angle_rad,
            ws.wiper_sweep_norm,
            ws.wiper_sweep_dir,
            ws.wiper_wake_strength,
        ],
        [
            bool_f(eq.has_clear_view_screen && ws.clear_view_screen),
            bool_f(eq.supports_rain_repellent && ws.rain_repellent),
            slot.near_m,
            slot.night_factor,
        ],
        [
            bool_f(eq.has_wiper),
            bool_f(eq.has_clear_view_screen),
            (eq.propulsion_layout as u32) as f32,
            eq.windshield_tilt_deg.to_radians(),
        ],
        [
            ws.glass_gravity_tan[0],
            ws.glass_gravity_tan[1],
            ws.glass_airflow_tan[0],
            ws.glass_airflow_tan[1],
        ],
        [
            ws.prop_swirl_rad_s,
            ws.engine_vibration,
            ws.reset_epoch as f32,
            0.0,
        ],
    ]
}

fn pack_tail(w: &WeatherRenderFrame, slot: &SlotUniformInputs) -> [[f32; 4]; 5] {
    let hc = &w.hurricane;
    let rw = &w.runway_lights;
    [
        [
            if hc.active { 1.0 } else { 0.0 },
            hc.eye_en_m[0],
            hc.eye_en_m[1],
            hc.eyewall_radius_m,
        ],
        [hc.outer_radius_m, hc.top_m, hc.intensity, hc.spin_sign],
        [
            if rw.active { 1.0 } else { 0.0 },
            rw.threshold_enu_m[0],
            rw.threshold_enu_m[1],
            rw.threshold_enu_m[2],
        ],
        [
            rw.far_end_enu_m[0],
            rw.far_end_enu_m[1],
            rw.far_end_enu_m[2],
            rw.width_m,
        ],
        [
            rw.intensity,
            w.storm_count.min(2) as f32,
            slot.viewport_px[0],
            slot.viewport_px[1],
        ],
    ]
}

pub(crate) fn pack_weather_uniform(
    w: &WeatherRenderFrame,
    slot: &SlotUniformInputs,
) -> [u8; WEATHER_UNIFORM_BYTES] {
    let floats = slot
        .clip_from_enu
        .to_cols_array()
        .into_iter()
        .chain(slot.inv_view_proj.to_cols_array())
        .chain(slot.enu_from_cam.to_cols_array())
        .chain(slot.body_from_enu.to_cols_array())
        .chain(pack_scalars(w, slot).into_iter().flatten())
        .chain(pack_cloud_rows(w).into_iter().flatten())
        .chain(pack_storm_rows(w).into_iter().flatten())
        .chain(pack_tail(w, slot).into_iter().flatten());

    let mut out = [0_u8; WEATHER_UNIFORM_BYTES];
    for (chunk, val) in out.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
        *chunk = val.to_le_bytes();
    }
    out
}
