//! One flat-screen path for the frame bundle and on-demand EFB rendering.
use super::{
    CameraViewPose, DesignFrame, FlightDeckError, HudContext, InstrumentSuite, OwnshipState,
    PanelData, Quat, ScreenView,
};
use indicate_instrument_hmd::{ScreenProjection, draw_screen_glance_projected};
use indicate_instrument_hud::draw_hud;

impl InstrumentSuite {
    pub(super) fn draw_screen(
        &mut self,
        data: &PanelData,
        context: &HudContext,
        frame: DesignFrame,
    ) -> Result<Vec<u8>, FlightDeckError> {
        let view = self.screen.update(context.projection.value.body_from_view);
        let readings = self.readings;
        let mut scene = self.write_2d_scene("hud", |writer| {
            super::device::marks(writer, readings, frame)?;
            match view {
                ScreenView::Forward => draw_hud(data, context, None, frame, writer),
                ScreenView::Glance => {
                    let proj = ScreenProjection {
                        body_from_view: context.projection.value.body_from_view,
                        vertical_fov_rad: context.projection.value.vertical_fov_rad,
                    };
                    draw_screen_glance_projected(data, proj, None, frame, writer)
                }
            }
            .map_err(|error| format!("{error:?}"))
        })?;
        super::device::handheld_labels(&mut scene, readings);
        Ok(scene)
    }
}

pub(super) fn compute_body_from_view_or_fpv(
    ownship: &OwnshipState,
    camera_view: Option<CameraViewPose>,
    fpv_look_offset_deg: Option<(f64, f64)>,
) -> Quat {
    let own_roll_deg = ownship.roll_deg.unwrap_or_default();
    let own_pitch_deg = ownship.pitch_deg.unwrap_or_default();
    let ned_from_body = |hdg_deg: f64| {
        Quat::from_euler(
            (own_roll_deg as f32).to_radians(),
            (own_pitch_deg as f32).to_radians(),
            (hdg_deg as f32).to_radians(),
        )
    };
    if let Some((yaw_deg, pitch_deg)) = fpv_look_offset_deg {
        if yaw_deg.abs() < 1e-6 && pitch_deg.abs() < 1e-6 {
            return Quat::IDENTITY;
        }
        let own_hdg_deg = ownship
            .true_heading_deg
            .or(ownship.ground_track_true_deg)
            .unwrap_or_default();
        let body = ned_from_body(own_hdg_deg);
        let view_pitch_deg = if pitch_deg == 0.0 {
            own_pitch_deg
        } else {
            (own_pitch_deg + pitch_deg).clamp(-89.9, 89.9)
        };
        let view = Quat::from_euler(
            (own_roll_deg as f32).to_radians(),
            (view_pitch_deg as f32).to_radians(),
            ((own_hdg_deg + yaw_deg) as f32).to_radians(),
        );
        return body.inverse().compose(view);
    }
    let Some(cam) = camera_view else {
        return Quat::IDENTITY;
    };
    let own_hdg_deg = ownship
        .true_heading_deg
        .or(ownship.ground_track_true_deg)
        .unwrap_or(cam.true_heading_deg);
    let body = ned_from_body(own_hdg_deg);
    let view = Quat::from_euler(
        (cam.roll_deg as f32).to_radians(),
        (cam.pitch_deg as f32).to_radians(),
        (cam.true_heading_deg as f32).to_radians(),
    );
    body.inverse().compose(view)
}

#[cfg(test)]
mod tests;
