//! Cycle-gated aeronautical navdata, tap picking, prefix search, AIRAC cycles, and vector sprite C-ABI bridge.

pub mod airac_ffi;

pub use airac_ffi::{flightdeck_airac_code_at_unix, flightdeck_chart_56day_cycle_json};

use super::FlightDeckByteBuffer;
use core::slice;
use flightdeck_core::navdata::style_layers::build_aero_style_layers_json;
use flightdeck_core::{
    DisplayMetrics, FlightDeckSession, MapSymbologyScale, NavdataCycleWindow,
    compute_map_symbology_scale, render_aero_sprite_rgba,
};

/// C-ABI cross-screen constant-visual-angle symbology scale profile computed in Rust.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FlightDeckMapSymbologyScale {
    /// Combined device + user scale factor (`1.0` on iPad Pro 11" baseline at standard preset).
    pub adaptive_scale: f32,
    /// Ownship aircraft symbol multiplier (`~36 pt` at baseline).
    pub ownship_icon_scale: f32,
    /// Traffic chevron/box multiplier at overview zoom `4`.
    pub traffic_icon_z4: f32,
    /// Traffic chevron/box multiplier at enroute zoom `8`.
    pub traffic_icon_z8: f32,
    /// Traffic chevron/box multiplier at terminal zoom `12`.
    pub traffic_icon_z12: f32,
    /// Traffic data-block label scale.
    pub traffic_label_scale: f32,
    /// Vertical offset for traffic labels anchored above symbol (`pt`).
    pub traffic_label_offset_above: f32,
    /// Vertical offset for traffic labels anchored below symbol (`pt`).
    pub traffic_label_offset_below: f32,
    /// Aeronautical point symbol multiplier at zoom `4`.
    pub aero_icon_z4: f32,
    /// Aeronautical point symbol multiplier at zoom `7`.
    pub aero_icon_z7: f32,
    /// Aeronautical point symbol multiplier at zoom `10`.
    pub aero_icon_z10: f32,
    /// Aeronautical point symbol multiplier at zoom `13`.
    pub aero_icon_z13: f32,
    /// Aeronautical identifier label scale.
    pub aero_label_scale: f32,
    /// Vertical offset below aeronautical point symbols (`pt`).
    pub aero_label_offset_y: f32,
    /// Route centerline width (`pt`).
    pub route_core_width: f32,
    /// Route dark casing stroke width (`pt`).
    pub route_casing_width: f32,
    /// Spatial declutter cell scale factor.
    pub declutter_cell_scale: f32,
}

impl From<MapSymbologyScale> for FlightDeckMapSymbologyScale {
    fn from(s: MapSymbologyScale) -> Self {
        Self {
            adaptive_scale: s.adaptive_scale,
            ownship_icon_scale: s.ownship_icon_scale,
            traffic_icon_z4: s.traffic_icon_z4,
            traffic_icon_z8: s.traffic_icon_z8,
            traffic_icon_z12: s.traffic_icon_z12,
            traffic_label_scale: s.traffic_label_scale,
            traffic_label_offset_above: s.traffic_label_offset_above,
            traffic_label_offset_below: s.traffic_label_offset_below,
            aero_icon_z4: s.aero_icon_z4,
            aero_icon_z7: s.aero_icon_z7,
            aero_icon_z10: s.aero_icon_z10,
            aero_icon_z13: s.aero_icon_z13,
            aero_label_scale: s.aero_label_scale,
            aero_label_offset_y: s.aero_label_offset_y,
            route_core_width: s.route_core_width,
            route_casing_width: s.route_casing_width,
            declutter_cell_scale: s.declutter_cell_scale,
        }
    }
}

impl From<FlightDeckMapSymbologyScale> for MapSymbologyScale {
    fn from(s: FlightDeckMapSymbologyScale) -> Self {
        Self {
            adaptive_scale: s.adaptive_scale,
            ownship_icon_scale: s.ownship_icon_scale,
            traffic_icon_z4: s.traffic_icon_z4,
            traffic_icon_z8: s.traffic_icon_z8,
            traffic_icon_z12: s.traffic_icon_z12,
            traffic_label_scale: s.traffic_label_scale,
            traffic_label_offset_above: s.traffic_label_offset_above,
            traffic_label_offset_below: s.traffic_label_offset_below,
            aero_icon_z4: s.aero_icon_z4,
            aero_icon_z7: s.aero_icon_z7,
            aero_icon_z10: s.aero_icon_z10,
            aero_icon_z13: s.aero_icon_z13,
            aero_label_scale: s.aero_label_scale,
            aero_label_offset_y: s.aero_label_offset_y,
            route_core_width: s.route_core_width,
            route_casing_width: s.route_casing_width,
            declutter_cell_scale: s.declutter_cell_scale,
        }
    }
}

/// C-ABI straight-alpha RGBA vector sprite emitted by Rust for native MapLibre hosts.
#[repr(C)]
pub struct FlightDeckSpriteImage {
    /// Image width in pixels (`0` when symbol is unknown).
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Backing pixel density scale (`1.0..=3.0`).
    pub pixel_ratio: f32,
    /// Horizontal anchor offset in pixels.
    pub anchor_x: f32,
    /// Vertical anchor offset in pixels.
    pub anchor_y: f32,
    /// Owned straight-alpha RGBA8 byte buffer (`width * height * 4`), freed via
    /// `flightdeck_byte_buffer_free`.
    pub buffer: FlightDeckByteBuffer,
}

impl FlightDeckSpriteImage {
    const fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            pixel_ratio: 1.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            buffer: FlightDeckByteBuffer::empty(),
        }
    }
}

/// Loads a `SIMWPT01` binary buffer and its strict UTC AIRAC cycle validity window into `session`.
///
/// # Safety
///
/// `session` must be valid or `NULL`; byte pointers must reference their declared byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_load_navdata_simwpt(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
    airac_utf8: *const u8,
    airac_len: usize,
    eff_date_utf8: *const u8,
    eff_date_len: usize,
    effective_from_utc_s: f64,
    effective_until_utc_s: f64,
) -> bool {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return false;
    };
    if bytes.is_null() || len == 0 {
        sess.clear_navdata();
        return false;
    }
    let data = unsafe { slice::from_raw_parts(bytes, len) };
    let airac_code = unsafe { read_utf8_arg(airac_utf8, airac_len) };
    let effective_date = unsafe { read_utf8_arg(eff_date_utf8, eff_date_len) };
    let cycle = NavdataCycleWindow {
        airac_code,
        effective_date,
        effective_from_utc_s,
        effective_until_utc_s,
    };
    sess.load_navdata_simwpt(data, cycle)
}

/// Supplements an already-loaded `SIMWPT01` pack with structured `SIMWPT02` airport flags.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer; `bytes` must
/// point to `len` readable bytes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_supplement_navdata_simwpt2(
    session: *mut FlightDeckSession,
    bytes: *const u8,
    len: usize,
) -> u32 {
    let Some(sess) = (unsafe { session.as_mut() }) else {
        return 0;
    };
    if bytes.is_null() || len == 0 {
        return 0;
    }
    let data = unsafe { slice::from_raw_parts(bytes, len) };
    u32::try_from(sess.supplement_navdata_simwpt_v2(data)).unwrap_or(u32::MAX)
}

/// Clears any loaded Earth navdata index in `session`.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_clear_navdata(session: *mut FlightDeckSession) {
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.clear_navdata();
    }
}

/// Overrides or clears the UTC wall clock used to enforce AIRAC cycle validity.
///
/// # Safety
///
/// `session` must be `NULL` or a valid mutable [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_navdata_clock(
    session: *mut FlightDeckSession,
    has_override: bool,
    utc_s: f64,
) {
    if let Some(sess) = unsafe { session.as_mut() } {
        sess.set_navdata_clock(has_override.then_some(utc_s));
    }
}

/// Returns zoom-decluttered GeoJSON (`FeatureCollection`) of airports, navaids, fixes, or
/// planetary sites (fails closed to empty when Earth navdata is unloaded or expired).
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_aero_points_geojson(
    session: *const FlightDeckSession,
    min_lat_deg: f64,
    min_lon_deg: f64,
    max_lat_deg: f64,
    max_lon_deg: f64,
    zoom: f64,
    category_mask: u32,
    chart_style_code: u8,
    opaque_paper_chart: bool,
    now_utc_s: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let json = sess.aero_points_geojson(
        (min_lat_deg, min_lon_deg, max_lat_deg, max_lon_deg),
        zoom,
        category_mask,
        chart_style_code,
        opaque_paper_chart,
        now_utc_s,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Picks the nearest visible nav point within `max_radius_m` of `(lat_deg, lon_deg)`.
///
/// Returns empty buffer when nothing matches or Earth navdata is expired/unloaded.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_pick_nav_point_json(
    session: *const FlightDeckSession,
    lat_deg: f64,
    lon_deg: f64,
    max_radius_m: f64,
    zoom: f64,
    category_mask: u32,
    now_utc_s: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let Some(json) = sess.pick_nav_point_json(
        lat_deg,
        lon_deg,
        max_radius_m,
        zoom,
        category_mask,
        now_utc_s,
    ) else {
        return FlightDeckByteBuffer::empty();
    };
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Searches loaded `SIMWPT01` or planetary landmarks by identifier prefix (empty `[]` if expired).
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `query_len > 0`, `query_utf8` must reference valid UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_search_nav_points_json(
    session: *const FlightDeckSession,
    query_utf8: *const u8,
    query_len: usize,
    has_near: bool,
    near_lat_deg: f64,
    near_lon_deg: f64,
    limit: u32,
    now_utc_s: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let query = unsafe { read_utf8_arg(query_utf8, query_len) };
    let near = has_near.then_some((near_lat_deg, near_lon_deg));
    let json = sess.search_nav_points_json(
        &query,
        near,
        usize::try_from(limit).unwrap_or(24),
        now_utc_s,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Searches loaded nav points with active map viewport bias, multi-format coords, PBD, and names.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `query_len > 0`, `query_utf8` must reference valid UTF-8.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn flightdeck_session_search_nav_points_viewport_json(
    session: *const FlightDeckSession,
    query_utf8: *const u8,
    query_len: usize,
    has_near: bool,
    near_lat_deg: f64,
    near_lon_deg: f64,
    has_viewport: bool,
    min_lat_deg: f64,
    min_lon_deg: f64,
    max_lat_deg: f64,
    max_lon_deg: f64,
    limit: u32,
    now_utc_s: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let query = unsafe { read_utf8_arg(query_utf8, query_len) };
    let near = has_near.then_some((near_lat_deg, near_lon_deg));
    let bbox = has_viewport.then_some((min_lat_deg, min_lon_deg, max_lat_deg, max_lon_deg));
    let json = sess.search_nav_points_with_viewport_json(
        &query,
        near,
        bbox,
        usize::try_from(limit).unwrap_or(24),
        now_utc_s,
    );
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

/// Opens or clears the offline `airspace.pmtiles` inspector archive on `session`.
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `path_len > 0`, `path_utf8` must reference readable UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_set_airspace_pmtiles_path(
    session: *const FlightDeckSession,
    path_utf8: *const u8,
    path_len: usize,
) -> bool {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return false;
    };
    let path = unsafe { read_utf8_arg(path_utf8, path_len) };
    sess.set_airspace_pmtiles_path((!path.is_empty()).then_some(path.as_str()))
}

/// Returns JSON array of airspaces enclosing `(lat_deg, lon_deg)`, low-to-high with frequencies.
///
/// # Safety
///
/// `session` must be `NULL` or a valid [`FlightDeckSession`] pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_airspaces_at_point_json(
    session: *const FlightDeckSession,
    lat_deg: f64,
    lon_deg: f64,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let bytes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sess.airspaces_at_point_json(lat_deg, lon_deg).into_bytes()
    }))
    .unwrap_or_else(|_| b"[]".to_vec());
    FlightDeckByteBuffer::from_vec(bytes)
}

/// Searches offline `airspace.pmtiles` volumes by identifier or name (`"[]"` when closed).
///
/// # Safety
///
/// `session` must be `NULL` or valid; if `query_len > 0`, `query_utf8` must reference valid UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_session_search_airspaces_json(
    session: *const FlightDeckSession,
    query_utf8: *const u8,
    query_len: usize,
    has_near: bool,
    near_lat_deg: f64,
    near_lon_deg: f64,
    limit: u32,
) -> FlightDeckByteBuffer {
    let Some(sess) = (unsafe { session.as_ref() }) else {
        return FlightDeckByteBuffer::empty();
    };
    let query = unsafe { read_utf8_arg(query_utf8, query_len) };
    let near = has_near.then_some((near_lat_deg, near_lon_deg));
    let bytes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sess.search_airspaces_json(&query, near, usize::try_from(limit).unwrap_or(16))
            .into_bytes()
    }))
    .unwrap_or_else(|_| b"[]".to_vec());
    FlightDeckByteBuffer::from_vec(bytes)
}

/// Computes the cross-screen adaptive symbology hierarchy profile for the given viewport metrics.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_compute_map_symbology_scale(
    viewport_width_pt: f32,
    viewport_height_pt: f32,
    pixels_per_inch: f32,
    backing_scale: f32,
    viewing_distance_mm: f32,
    user_scale: f32,
) -> FlightDeckMapSymbologyScale {
    compute_map_symbology_scale(DisplayMetrics {
        viewport_width_pt,
        viewport_height_pt,
        pixels_per_inch,
        backing_scale,
        viewing_distance_mm,
        user_scale,
    })
    .into()
}

/// Rasterizes a canonical FAA vector symbol (`"apt_towered_hard"`, `"nav_vortac"`, etc.) into
/// straight-alpha RGBA bytes in pure Rust.
///
/// # Safety
///
/// When `spec_len > 0`, `spec_utf8` must reference `spec_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_render_aero_sprite_rgba(
    spec_utf8: *const u8,
    spec_len: usize,
    pixel_ratio: f32,
) -> FlightDeckSpriteImage {
    let spec = unsafe { read_utf8_arg(spec_utf8, spec_len) };
    let Some(sprite) = render_aero_sprite_rgba(spec.trim(), pixel_ratio) else {
        return FlightDeckSpriteImage::empty();
    };
    FlightDeckSpriteImage {
        width: sprite.width,
        height: sprite.height,
        pixel_ratio: sprite.pixel_ratio,
        anchor_x: sprite.anchor_x,
        anchor_y: sprite.anchor_y,
        buffer: FlightDeckByteBuffer::from_vec(sprite.rgba),
    }
}

/// Builds canonical aeronautical MapLibre style layers JSON array (`kind`: `0 = iac_runways`,
/// `1 = aero_nav_symbols`, `2 = physical_beacons`) shared across all EFB & simulator targets.
///
/// # Safety
///
/// Byte pointers must reference their declared UTF-8 lengths when non-zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flightdeck_aero_style_layers_json(
    kind: u8,
    source_name_utf8: *const u8,
    source_name_len: usize,
    source_layer_utf8: *const u8,
    source_layer_len: usize,
    on_paper_chart: bool,
    scale: FlightDeckMapSymbologyScale,
) -> FlightDeckByteBuffer {
    let source_name = unsafe { read_utf8_arg(source_name_utf8, source_name_len) };
    let source_layer_owned = unsafe { read_utf8_arg(source_layer_utf8, source_layer_len) };
    let source_layer = (!source_layer_owned.is_empty()).then_some(source_layer_owned.as_str());
    let scale = MapSymbologyScale::from(scale);
    let json =
        build_aero_style_layers_json(kind, &source_name, source_layer, on_paper_chart, scale);
    FlightDeckByteBuffer::from_vec(json.into_bytes())
}

unsafe fn read_utf8_arg(ptr: *const u8, len: usize) -> String {
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    let bytes = unsafe { slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(bytes).into_owned()
}
