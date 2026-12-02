//! Cross-screen constant-visual-angle avionics map symbology scaling engine.
//!
//! Derives a unified hierarchy of icon multipliers, typography scales, label anchor offsets, and
//! route line widths anchored to Ownship (`~36 pt` / `~6.9 mm` on an iPad Pro 11" baseline at
//! `520 mm` viewing distance), adapting automatically across iPhone, iPad mini, iPad Pro, and
//! macOS/Desktop displays per FAA AC 25-11B and RTCA DO-257A human-factors ergonomics.

/// Physical viewport & display characteristics provided by the thin native host shell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayMetrics {
    /// Viewport width in logical UI points.
    pub viewport_width_pt: f32,
    /// Viewport height in logical UI points.
    pub viewport_height_pt: f32,
    /// Physical panel pixel density in pixels per inch (`<= 0` defaults to `264.0`).
    pub pixels_per_inch: f32,
    /// Native point-to-pixel backing factor (`1.0..=3.0`, `<= 0` defaults to `2.0`).
    pub backing_scale: f32,
    /// Viewing distance in millimetres (`<= 0` infers ergonomically from device form factor).
    pub viewing_distance_mm: f32,
    /// User preference scale preset (`0.75..=1.45`, `<= 0` defaults to `1.0`).
    pub user_scale: f32,
}

impl Default for DisplayMetrics {
    fn default() -> Self {
        Self {
            viewport_width_pt: 1210.0,
            viewport_height_pt: 834.0,
            pixels_per_inch: 264.0,
            backing_scale: 2.0,
            viewing_distance_mm: 520.0,
            user_scale: 1.0,
        }
    }
}

/// Unified, screen-adaptive scale profile shared across all MapLibre symbol & route layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapSymbologyScale {
    /// Combined device + user scale factor (`1.0` on iPad Pro 11" baseline at standard preset).
    pub adaptive_scale: f32,
    /// Scale multiplier applied to the `31 pt` ownship aircraft silhouette (`~36 pt` at `1.0x`).
    pub ownship_icon_scale: f32,
    /// CDTI traffic chevron/box scale at regional zoom (`z = 4`).
    pub traffic_icon_z4: f32,
    /// CDTI traffic chevron/box scale at enroute zoom (`z = 8`).
    pub traffic_icon_z8: f32,
    /// CDTI traffic chevron/box scale at terminal zoom (`z = 12`).
    pub traffic_icon_z12: f32,
    /// CDTI traffic data-block label scale.
    pub traffic_label_scale: f32,
    /// Vertical MapLibre offset for above-target CDTI traffic tags (`pt`).
    pub traffic_label_offset_above: f32,
    /// Vertical MapLibre offset for below-target CDTI traffic tags (`pt`).
    pub traffic_label_offset_below: f32,
    /// Aeronautical point symbol (`airport` / `navaid` / `fix`) scale at overview zoom (`z = 4`).
    pub aero_icon_z4: f32,
    /// Aeronautical point symbol scale at regional zoom (`z = 7`).
    pub aero_icon_z7: f32,
    /// Aeronautical point symbol scale at enroute zoom (`z = 10`).
    pub aero_icon_z10: f32,
    /// Aeronautical point symbol scale at terminal zoom (`z = 13`).
    pub aero_icon_z13: f32,
    /// Aeronautical ident/lighting badge label scale.
    pub aero_label_scale: f32,
    /// Vertical MapLibre offset below aeronautical symbols for identifier tags (`pt`).
    pub aero_label_offset_y: f32,
    /// Active/planned route centerline stroke width (`pt`).
    pub route_core_width: f32,
    /// Active/planned route dark backdrop casing stroke width (`pt`).
    pub route_casing_width: f32,
    /// Declutter Mercator cell multiplier passed into spatial collision suppression.
    pub declutter_cell_scale: f32,
}

impl Default for MapSymbologyScale {
    fn default() -> Self {
        compute_map_symbology_scale(DisplayMetrics::default())
    }
}

/// Computes an ergonomic, constant-visual-angle symbology hierarchy for `metrics`.
#[must_use]
pub fn compute_map_symbology_scale(metrics: DisplayMetrics) -> MapSymbologyScale {
    let ppi = if metrics.pixels_per_inch.is_finite() && metrics.pixels_per_inch > 0.0 {
        metrics.pixels_per_inch
    } else {
        264.0
    };
    let backing = if metrics.backing_scale.is_finite() && metrics.backing_scale > 0.0 {
        metrics.backing_scale.clamp(1.0, 3.0)
    } else {
        2.0
    };
    let viewing_mm = infer_viewing_distance_mm(metrics, ppi);
    let user_scale = if metrics.user_scale.is_finite() && metrics.user_scale > 0.0 {
        metrics.user_scale.clamp(0.75, 1.45)
    } else {
        1.0
    };

    let pt_per_inch = (ppi / backing).clamp(72.0, 220.0);
    let raw_adaptive = (viewing_mm / 520.0) * (pt_per_inch / 132.0);
    let device_scale = raw_adaptive.clamp(0.84, 1.32);
    let adaptive = (device_scale * user_scale).clamp(0.75, 1.65);
    let root_adaptive = adaptive.sqrt();

    MapSymbologyScale {
        adaptive_scale: adaptive,
        ownship_icon_scale: 1.16 * adaptive,
        traffic_icon_z4: 0.98 * adaptive,
        traffic_icon_z8: 1.10 * adaptive,
        traffic_icon_z12: 1.20 * adaptive,
        traffic_label_scale: 1.04 * adaptive,
        traffic_label_offset_above: -18.0 * adaptive,
        traffic_label_offset_below: 17.0 * adaptive,
        aero_icon_z4: 0.82 * adaptive,
        aero_icon_z7: 0.94 * adaptive,
        aero_icon_z10: 1.05 * adaptive,
        aero_icon_z13: 1.16 * adaptive,
        aero_label_scale: adaptive,
        aero_label_offset_y: 16.0 * adaptive,
        route_core_width: 4.2 * root_adaptive,
        route_casing_width: 7.2 * root_adaptive,
        declutter_cell_scale: adaptive,
    }
}

fn infer_viewing_distance_mm(metrics: DisplayMetrics, ppi: f32) -> f32 {
    if metrics.viewing_distance_mm.is_finite() && metrics.viewing_distance_mm > 0.0 {
        return metrics.viewing_distance_mm.clamp(250.0, 1_500.0);
    }
    let w = if metrics.viewport_width_pt.is_finite() && metrics.viewport_width_pt > 0.0 {
        metrics.viewport_width_pt
    } else {
        1210.0
    };
    let h = if metrics.viewport_height_pt.is_finite() && metrics.viewport_height_pt > 0.0 {
        metrics.viewport_height_pt
    } else {
        834.0
    };
    let short_edge = w.min(h);
    if short_edge < 500.0 {
        350.0
    } else if short_edge < 780.0 && ppi >= 290.0 {
        460.0
    } else if short_edge <= 1080.0 {
        520.0
    } else {
        650.0
    }
}
