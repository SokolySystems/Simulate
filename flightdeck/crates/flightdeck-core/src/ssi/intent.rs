//! Serializable operator intents driving [`super::SsiState`].

use super::state::{
    SSI_MAX_TILT_DEG, SSI_MAX_ZOOM_M_PER_M, SSI_MIN_TILT_DEG, SSI_MIN_ZOOM_M_PER_M,
    SSI_ROTATE_DEADZONE_DEG, SSI_TILT_DEADZONE_DEG, SsiClipShape, SsiMode, SsiOrientationMode,
    SsiState,
};
use great_circle::EARTH_MEAN_RADIUS_M;
use serde::{Deserialize, Serialize};

/// Platform-agnostic interaction intent accepted by [`SsiState::apply_intent`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SsiIntent {
    /// Transitions SSI toward `mode` (`hidden`, `floating_globe`, `vr_planning`).
    SetMode {
        /// Desired display mode.
        mode: SsiMode,
    },
    /// Toggles between `floating_globe` and `vr_planning`.
    ToggleVrPlanning,
    /// Sets the independent orientation mode (`north_up` / `heading_up`) and resets manual twist.
    SetOrientationMode {
        /// Desired base orientation mode.
        mode: SsiOrientationMode,
    },
    /// Toggles between `north_up` and `heading_up`, resetting manual twist and re-centering ownship.
    ToggleOrientationMode,
    /// Multiplies zoom magnification (`factor > 1.0` zooms in, clamped to valid scale bounds).
    PinchZoom {
        /// Relative magnification factor (`> 0.0`).
        factor: f64,
    },
    /// Applies user orbit yaw/tilt deltas in degrees.
    OrbitDrag {
        /// Yaw increment in degrees.
        delta_yaw_deg: f32,
        /// Tilt increment in degrees.
        delta_tilt_deg: f32,
    },
    /// Applies a two-hand twist delta (`deg`) guarded by [`SSI_ROTATE_DEADZONE_DEG`].
    TwoHandRotate {
        /// Signed twist increment in degrees.
        delta_yaw_deg: f32,
    },
    /// Ends the active two-hand rotate gesture, snapping back to `0°` if deadzone was not broken.
    EndRotateGesture,
    /// Applies a two-hand vertical tilt delta (`deg`) guarded by [`SSI_TILT_DEADZONE_DEG`].
    TwoHandTilt {
        /// Signed tilt increment in degrees (`> 0` tilts top away into 3D oblique view).
        delta_tilt_deg: f32,
    },
    /// Ends the active two-hand tilt gesture, snapping back to `0°` if deadzone was not broken.
    EndTiltGesture,
    /// Updates gaze focus and active gesture flags driving the 3.0s auto-return timer.
    SetInteractionFocus {
        /// Whether the pilot gaze cone currently intersects the SSI.
        focused: bool,
        /// Whether a hand gesture is currently manipulating the SSI.
        gesture_active: bool,
    },
    /// Pans the geographic focus by local East/North metres and disables `follow_ownship`.
    PanGeo {
        /// Eastward shift in metres.
        delta_east_m: f64,
        /// Northward shift in metres.
        delta_north_m: f64,
    },
    /// Re-enables automatic ownship tracking and resets manual rotation.
    RecenterOwnship,
    /// Selects the physical clip volume shape (`sphere` or `cylinder`).
    SetClipShape {
        /// Target clip shape.
        shape: SsiClipShape,
    },
    /// Selects or clears a traffic track highlight inside the SSI.
    SelectTrack {
        /// Track identifier from `TrafficDisplayTarget::track_id`, or `None`.
        track_id: Option<u64>,
    },
    /// Selects or clears an active route waypoint index inside the SSI.
    SelectWaypoint {
        /// Zero-based route waypoint index, or `None`.
        index: Option<usize>,
    },
    /// Pins or clears a geo-referenced d-TPP chart quad (`[[lat_deg, lon_deg]; 4]`).
    SetPinnedPlateQuad {
        /// Four WGS-84 chart corners `[lat_deg, lon_deg]`, or `None` to unpin.
        corners: Option<[[f64; 2]; 4]>,
    },
}

impl SsiState {
    /// Applies one decoded [`SsiIntent`] to `self` with strict finite/range guards.
    pub fn apply_intent(&mut self, intent: SsiIntent) {
        match intent {
            SsiIntent::SetMode { mode } => self.set_target_mode(mode),
            SsiIntent::ToggleVrPlanning => {
                let next = if self.target_mode == SsiMode::VrPlanning {
                    SsiMode::FloatingGlobe
                } else {
                    SsiMode::VrPlanning
                };
                self.set_target_mode(next);
            }
            SsiIntent::SetOrientationMode { mode } => {
                self.orientation_mode = mode;
                self.reset_manual_rotation();
                self.follow_ownship = true;
            }
            SsiIntent::ToggleOrientationMode => {
                self.orientation_mode = match self.orientation_mode {
                    SsiOrientationMode::NorthUp => SsiOrientationMode::HeadingUp,
                    SsiOrientationMode::HeadingUp => SsiOrientationMode::NorthUp,
                };
                self.reset_manual_rotation();
                self.follow_ownship = true;
            }
            SsiIntent::PinchZoom { factor } => {
                if factor.is_finite() && factor > 0.0 {
                    let next = self.zoom_scale_m_per_m / factor;
                    self.zoom_scale_m_per_m =
                        next.clamp(SSI_MIN_ZOOM_M_PER_M, SSI_MAX_ZOOM_M_PER_M);
                }
            }
            SsiIntent::OrbitDrag {
                delta_yaw_deg,
                delta_tilt_deg,
            } => self.apply_orbit_drag(delta_yaw_deg, delta_tilt_deg),
            SsiIntent::TwoHandRotate { delta_yaw_deg } => self.apply_two_hand_rotate(delta_yaw_deg),
            SsiIntent::EndRotateGesture => self.end_rotate_gesture(),
            SsiIntent::TwoHandTilt { delta_tilt_deg } => self.apply_two_hand_tilt(delta_tilt_deg),
            SsiIntent::EndTiltGesture => self.end_tilt_gesture(),
            SsiIntent::SetInteractionFocus {
                focused,
                gesture_active,
            } => self.set_interaction_focus(focused, gesture_active),
            SsiIntent::PanGeo {
                delta_east_m,
                delta_north_m,
            } => self.pan_geo(delta_east_m, delta_north_m),
            SsiIntent::RecenterOwnship => {
                self.follow_ownship = true;
                self.reset_manual_rotation();
            }
            SsiIntent::SetClipShape { shape } => self.clip_shape = shape,
            SsiIntent::SelectTrack { track_id } => self.selected_track_id = track_id,
            SsiIntent::SelectWaypoint { index } => self.selected_waypoint_index = index,
            SsiIntent::SetPinnedPlateQuad { corners } => {
                self.pinned_plate_corners_wgs84 = corners.and_then(validate_plate_corners);
            }
        }
    }

    /// Parses UTF-8 JSON into [`SsiIntent`] and applies it, returning `false` on malformed input.
    pub fn apply_intent_json(&mut self, json_utf8: &str) -> bool {
        let Ok(intent) = serde_json::from_str::<SsiIntent>(json_utf8) else {
            return false;
        };
        self.apply_intent(intent);
        true
    }

    fn apply_orbit_drag(&mut self, delta_yaw_deg: f32, delta_tilt_deg: f32) {
        if delta_yaw_deg.is_finite() {
            let wrapped = wrap_signed_deg(self.manual_yaw_offset_deg + delta_yaw_deg);
            self.manual_yaw_offset_deg = wrapped;
            self.yaw_offset_deg = wrapped;
            self.focus_lost_sec = 0.0;
        }
        if delta_tilt_deg.is_finite() {
            self.tilt_deg = (self.tilt_deg + delta_tilt_deg).clamp(-85.0, 85.0);
        }
    }

    fn apply_two_hand_rotate(&mut self, delta_yaw_deg: f32) {
        if !delta_yaw_deg.is_finite() {
            return;
        }
        self.gesture_active = true;
        self.focus_lost_sec = 0.0;
        self.accumulated_twist_deg += delta_yaw_deg;
        if !self.rotation_unlocked {
            if self.accumulated_twist_deg.abs() < SSI_ROTATE_DEADZONE_DEG {
                return;
            }
            self.rotation_unlocked = true;
            let excess = self.accumulated_twist_deg
                - self.accumulated_twist_deg.signum() * SSI_ROTATE_DEADZONE_DEG;
            let wrapped = wrap_signed_deg(self.manual_yaw_offset_deg + excess);
            self.manual_yaw_offset_deg = wrapped;
            self.yaw_offset_deg = wrapped;
        } else {
            let wrapped = wrap_signed_deg(self.manual_yaw_offset_deg + delta_yaw_deg);
            self.manual_yaw_offset_deg = wrapped;
            self.yaw_offset_deg = wrapped;
        }
    }

    fn end_rotate_gesture(&mut self) {
        self.gesture_active = false;
        self.accumulated_twist_deg = 0.0;
        if !self.rotation_unlocked {
            self.manual_yaw_offset_deg = 0.0;
            self.yaw_offset_deg = 0.0;
        }
        self.rotation_unlocked = false;
    }

    fn apply_two_hand_tilt(&mut self, delta_tilt_deg: f32) {
        if !delta_tilt_deg.is_finite() {
            return;
        }
        self.gesture_active = true;
        self.focus_lost_sec = 0.0;
        self.accumulated_tilt_deg += delta_tilt_deg;
        if !self.tilt_unlocked {
            if self.accumulated_tilt_deg.abs() < SSI_TILT_DEADZONE_DEG {
                return;
            }
            self.tilt_unlocked = true;
            let excess = self.accumulated_tilt_deg
                - self.accumulated_tilt_deg.signum() * SSI_TILT_DEADZONE_DEG;
            self.manual_tilt_offset_deg =
                (self.manual_tilt_offset_deg + excess).clamp(SSI_MIN_TILT_DEG, SSI_MAX_TILT_DEG);
        } else {
            self.manual_tilt_offset_deg = (self.manual_tilt_offset_deg + delta_tilt_deg)
                .clamp(SSI_MIN_TILT_DEG, SSI_MAX_TILT_DEG);
        }
    }

    fn end_tilt_gesture(&mut self) {
        self.gesture_active = false;
        self.accumulated_tilt_deg = 0.0;
        if !self.tilt_unlocked {
            self.manual_tilt_offset_deg = 0.0;
        }
        self.tilt_unlocked = false;
    }

    fn set_interaction_focus(&mut self, focused: bool, gesture_active: bool) {
        self.focused = focused;
        self.gesture_active = gesture_active;
        if focused || gesture_active {
            self.focus_lost_sec = 0.0;
        }
        if !gesture_active {
            self.accumulated_twist_deg = 0.0;
            self.rotation_unlocked = false;
            self.accumulated_tilt_deg = 0.0;
            self.tilt_unlocked = false;
        }
    }

    fn pan_geo(&mut self, delta_east_m: f64, delta_north_m: f64) {
        if !delta_east_m.is_finite() || !delta_north_m.is_finite() {
            return;
        }
        let cos_lat = self.center_lat_deg.to_radians().cos().abs().max(0.05);
        let dlat = (delta_north_m / EARTH_MEAN_RADIUS_M).to_degrees();
        let dlon = (delta_east_m / (EARTH_MEAN_RADIUS_M * cos_lat)).to_degrees();
        self.center_lat_deg = (self.center_lat_deg + dlat).clamp(-89.999, 89.999);
        self.center_lon_deg = (self.center_lon_deg + dlon + 180.0).rem_euclid(360.0) - 180.0;
        self.follow_ownship = false;
        self.focus_lost_sec = 0.0;
    }
}

fn wrap_signed_deg(deg: f32) -> f32 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

fn validate_plate_corners(corners: [[f64; 2]; 4]) -> Option<[(f64, f64); 4]> {
    for [lat, lon] in corners {
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return None;
        }
    }
    let [c0, c1, c2, c3] = corners;
    Some([
        (c0[0], c0[1]),
        (c1[0], c1[1]),
        (c2[0], c2[1]),
        (c3[0], c3[1]),
    ])
}
