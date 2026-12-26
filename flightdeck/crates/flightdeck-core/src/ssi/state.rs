//! Pure-Rust state machine for the Floating 3D Spatial Situation Instrument (`SSI`).

use great_circle::EARTH_MEAN_RADIUS_M;
use serde::{Deserialize, Serialize};

/// Locked physical radius of the floating SSI bubble in cabin space (`0.175 m` -> `35 cm` diameter).
pub const SSI_PHYSICAL_RADIUS_M: f32 = 0.175;
/// Minimum zoom scale (`1,500` real metres per physical metre -> `~262.5 m` bubble radius).
pub const SSI_MIN_ZOOM_M_PER_M: f64 = 1_500.0;
/// Whole-Earth fit zoom scale (`6,371,008.8 / 0.175 ≈ 36,405,764.6 m/m`).
pub const SSI_WHOLE_EARTH_ZOOM_M_PER_M: f64 = EARTH_MEAN_RADIUS_M / 0.175;
/// Maximum zoom scale (`45,000,000` real metres per physical metre -> full Earth fits inside `35 cm`).
pub const SSI_MAX_ZOOM_M_PER_M: f64 = 45_000_000.0;
/// Default terminal-area zoom scale (`180,000` -> `~31.5 km` / `~17 NM` radius).
pub const SSI_DEFAULT_ZOOM_M_PER_M: f64 = 180_000.0;
/// Default cabin-relative placement `[right, up, -forward]` in metres (`pitch -25°`, `yaw +30°`, `0.78 m`).
pub const SSI_DEFAULT_ANCHOR_CABIN_M: [f32; 3] = crate::hwd_config::DEFAULT_SSI_ANCHOR_CABIN_M;
/// Duration of the smooth `FloatingGlobe <-> VrPlanning` transition in seconds.
pub const SSI_TRANSITION_DURATION_S: f32 = 0.45;
/// Cylinder half-height relative to [`SSI_PHYSICAL_RADIUS_M`].
pub const SSI_CYLINDER_HALF_HEIGHT_RATIO: f32 = 0.55;
/// Anti-misrotation deadzone (`deg`) required before two-hand twist unlocks manual rotation.
pub const SSI_ROTATE_DEADZONE_DEG: f32 = 12.0;
/// Anti-mistilt deadzone (`deg`) required before two-hand vertical drag unlocks manual tilt.
pub const SSI_TILT_DEADZONE_DEG: f32 = 8.0;
/// Minimum manual tilt offset (`deg`) keeping SSI text safely upright.
pub const SSI_MIN_TILT_DEG: f32 = -45.0;
/// Maximum manual tilt offset (`deg`) keeping SSI below the `55°` horizon symbol threshold.
pub const SSI_MAX_TILT_DEG: f32 = 45.0;
/// Unfocused/idle duration (`s`) before manual rotation, tilt, and pan smoothly return home.
pub const SSI_FOCUS_RETURN_DELAY_S: f32 = 3.0;

/// Operating mode of the 3D Spatial Situation Instrument (`SSI`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SsiMode {
    /// SSI is hidden from rendering (minimal passthrough cockpit).
    Hidden,
    /// Floating 35 cm 3D globe/slice clipped inside cabin space.
    #[default]
    FloatingGlobe,
    /// Unbounded opaque VR flight-planning world sharing the same scene state.
    VrPlanning,
}

/// Independent map heading reference mode for the floating SSI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SsiOrientationMode {
    /// Geographic North points upward on the SSI face.
    #[default]
    NorthUp,
    /// Ownship true heading/track points upward on the SSI face.
    HeadingUp,
}

/// Physical clip-volume geometry for [`SsiMode::FloatingGlobe`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SsiClipShape {
    /// Spherical bubble clip (`r <= radius_m`).
    #[default]
    Sphere,
    /// Cylindrical tactical slice clip (`horiz_r <= radius_m && |up| <= half_height_m`).
    Cylinder,
}

/// Effective clip volume emitted in [`super::SsiRenderFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SsiClipVolume {
    /// Finite spherical clip around the cabin anchor.
    Spherical {
        /// Sphere radius in cabin metres.
        radius_m: f32,
    },
    /// Finite vertical cylinder clip around the cabin anchor.
    Cylindrical {
        /// Cylinder radius in cabin metres.
        radius_m: f32,
        /// Half-height above/below the anchor in cabin metres.
        half_height_m: f32,
    },
    /// Unbounded world (`VrPlanning` mode).
    Unbounded,
}

/// Persistent pure-Rust SSI camera, clip, orientation, gesture, and selection state.
#[derive(Clone, Debug, PartialEq)]
pub struct SsiState {
    /// Current effective display mode.
    pub mode: SsiMode,
    /// Target mode being animated toward.
    pub target_mode: SsiMode,
    /// Normalized transition progress (`0.0 = FloatingGlobe` .. `1.0 = VrPlanning`).
    pub transition_t: f32,
    /// Focus latitude in WGS-84 degrees.
    pub center_lat_deg: f64,
    /// Focus longitude in WGS-84 degrees.
    pub center_lon_deg: f64,
    /// Focus altitude above MSL/datum in metres.
    pub center_alt_m: f64,
    /// Whether the SSI focus tracks ownship automatically.
    pub follow_ownship: bool,
    /// Independent `NorthUp` / `HeadingUp` base orientation mode.
    pub orientation_mode: SsiOrientationMode,
    /// Real-world metres per SSI physical metre (`SSI_MIN_ZOOM_M_PER_M..=SSI_MAX_ZOOM_M_PER_M`).
    pub zoom_scale_m_per_m: f64,
    /// User orbit/manual yaw offset in degrees `(-180, 180]` (mirrored with `manual_yaw_offset_deg`).
    pub yaw_offset_deg: f32,
    /// Temporary manual yaw offset in degrees `(-180, 180]` applied on top of `orientation_mode`.
    pub manual_yaw_offset_deg: f32,
    /// Accumulated two-hand twist angle (`deg`) before unlocking manual rotation.
    pub accumulated_twist_deg: f32,
    /// Whether the current two-hand gesture passed [`SSI_ROTATE_DEADZONE_DEG`].
    pub rotation_unlocked: bool,
    /// Temporary manual tilt offset in degrees `[SSI_MIN_TILT_DEG, SSI_MAX_TILT_DEG]`.
    pub manual_tilt_offset_deg: f32,
    /// Accumulated two-hand vertical drag angle (`deg`) before unlocking manual tilt.
    pub accumulated_tilt_deg: f32,
    /// Whether the current two-hand gesture passed [`SSI_TILT_DEADZONE_DEG`].
    pub tilt_unlocked: bool,
    /// Whether the pilot's gaze is currently focused near the SSI.
    pub focused: bool,
    /// Whether a hand gesture is currently manipulating the SSI.
    pub gesture_active: bool,
    /// Elapsed idle/unfocused time in seconds before auto-return triggers at `3.0 s`.
    pub focus_lost_sec: f32,
    /// User orbit tilt in degrees `[-85, 85]`.
    pub tilt_deg: f32,
    /// Cabin-relative anchor offset `[right, up, -forward]` in metres.
    pub anchor_offset_cabin_m: [f32; 3],
    /// Active floating clip-volume shape.
    pub clip_shape: SsiClipShape,
    /// Selected traffic track identifier (`SurveillanceEngine` track ID).
    pub selected_track_id: Option<u64>,
    /// Selected active route waypoint index.
    pub selected_waypoint_index: Option<usize>,
    /// Optional geo-referenced d-TPP chart corners `(lat_deg, lon_deg)` × 4.
    pub pinned_plate_corners_wgs84: Option<[(f64, f64); 4]>,
}

impl Default for SsiState {
    fn default() -> Self {
        Self::new()
    }
}

impl SsiState {
    /// Creates an initialized [`SsiState`] centered at `(40.6895, -74.1745, 0.0)` with
    /// `follow_ownship = true`, `NorthUp`, and cabin-fixed placement `(-25°, +30°, 0.78 m)`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            mode: SsiMode::FloatingGlobe,
            target_mode: SsiMode::FloatingGlobe,
            transition_t: 0.0,
            center_lat_deg: 40.6895,
            center_lon_deg: -74.1745,
            center_alt_m: 0.0,
            follow_ownship: true,
            orientation_mode: SsiOrientationMode::NorthUp,
            zoom_scale_m_per_m: SSI_DEFAULT_ZOOM_M_PER_M,
            yaw_offset_deg: 0.0,
            manual_yaw_offset_deg: 0.0,
            accumulated_twist_deg: 0.0,
            rotation_unlocked: false,
            manual_tilt_offset_deg: 0.0,
            accumulated_tilt_deg: 0.0,
            tilt_unlocked: false,
            focused: true,
            gesture_active: false,
            focus_lost_sec: 0.0,
            tilt_deg: 25.0,
            anchor_offset_cabin_m: SSI_DEFAULT_ANCHOR_CABIN_M,
            clip_shape: SsiClipShape::Sphere,
            selected_track_id: None,
            selected_waypoint_index: None,
            pinned_plate_corners_wgs84: None,
        }
    }

    /// Advances mode transition and 3.0s focus-lost auto-return smoothly by `dt_s` seconds.
    pub fn step(&mut self, dt_s: f32) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        let dt = dt_s.min(0.25);
        self.step_mode_transition(dt);
        self.step_focus_return(dt);
    }

    fn step_mode_transition(&mut self, dt: f32) {
        let rate = 1.0 / SSI_TRANSITION_DURATION_S;
        let goal = if self.target_mode == SsiMode::VrPlanning {
            1.0_f32
        } else {
            0.0_f32
        };
        if (self.transition_t - goal).abs() <= dt * rate {
            self.transition_t = goal;
            self.mode = self.target_mode;
        } else if self.transition_t < goal {
            self.transition_t = (self.transition_t + dt * rate).min(1.0);
        } else {
            self.transition_t = (self.transition_t - dt * rate).max(0.0);
        }
    }

    fn step_focus_return(&mut self, dt: f32) {
        if self.focused || self.gesture_active {
            self.focus_lost_sec = 0.0;
            return;
        }
        self.focus_lost_sec = (self.focus_lost_sec + dt).min(60.0);
        if self.focus_lost_sec < SSI_FOCUS_RETURN_DELAY_S {
            return;
        }
        self.follow_ownship = true;
        let decay = (-dt * 6.0).exp();
        self.manual_yaw_offset_deg *= decay;
        if self.manual_yaw_offset_deg.abs() < 0.15 {
            self.manual_yaw_offset_deg = 0.0;
        }
        self.yaw_offset_deg = self.manual_yaw_offset_deg;
        self.manual_tilt_offset_deg *= decay;
        if self.manual_tilt_offset_deg.abs() < 0.15 {
            self.manual_tilt_offset_deg = 0.0;
        }
    }

    /// Resets temporary manual rotation, manual tilt, and deadzone state immediately.
    pub fn reset_manual_rotation(&mut self) {
        self.manual_yaw_offset_deg = 0.0;
        self.yaw_offset_deg = 0.0;
        self.accumulated_twist_deg = 0.0;
        self.rotation_unlocked = false;
        self.manual_tilt_offset_deg = 0.0;
        self.accumulated_tilt_deg = 0.0;
        self.tilt_unlocked = false;
        self.focus_lost_sec = 0.0;
    }

    /// Computes the active [`SsiClipVolume`] from `mode`, `transition_t`, and `clip_shape`.
    #[must_use]
    pub fn effective_clip_volume(&self) -> SsiClipVolume {
        if self.mode == SsiMode::VrPlanning && self.transition_t >= 0.99 {
            return SsiClipVolume::Unbounded;
        }
        let t = self.transition_t.clamp(0.0, 1.0);
        let radius_m = if t <= 0.0 {
            SSI_PHYSICAL_RADIUS_M
        } else {
            SSI_PHYSICAL_RADIUS_M / (1.0 - t).max(0.05)
        };
        match self.clip_shape {
            SsiClipShape::Sphere => SsiClipVolume::Spherical { radius_m },
            SsiClipShape::Cylinder => SsiClipVolume::Cylindrical {
                radius_m,
                half_height_m: radius_m * SSI_CYLINDER_HALF_HEIGHT_RATIO,
            },
        }
    }

    /// Returns `true` when the environment should render opaquely (`VrPlanning` or `t >= 0.5`).
    #[must_use]
    pub fn opaque_environment(&self) -> bool {
        self.mode == SsiMode::VrPlanning || self.transition_t >= 0.5
    }

    /// Updates `(center_lat_deg, center_lon_deg, center_alt_m)` when `follow_ownship` is enabled.
    pub fn sync_ownship_center(&mut self, lat_deg: f64, lon_deg: f64, alt_m: f64) {
        if self.follow_ownship && lat_deg.is_finite() && lon_deg.is_finite() {
            self.center_lat_deg = lat_deg.clamp(-89.999, 89.999);
            self.center_lon_deg = (lon_deg + 180.0).rem_euclid(360.0) - 180.0;
            if alt_m.is_finite() {
                self.center_alt_m = alt_m;
            }
        }
    }

    /// Switches target mode immediately, initiating smooth transitions for `VrPlanning`.
    pub fn set_target_mode(&mut self, mode: SsiMode) {
        self.target_mode = mode;
        if mode == SsiMode::Hidden && self.transition_t <= 0.0 {
            self.mode = SsiMode::Hidden;
        } else if mode == SsiMode::FloatingGlobe && self.mode == SsiMode::Hidden {
            self.mode = SsiMode::FloatingGlobe;
            self.transition_t = 0.0;
        } else if mode == SsiMode::VrPlanning && self.mode == SsiMode::Hidden {
            self.mode = SsiMode::FloatingGlobe;
        }
    }
}
