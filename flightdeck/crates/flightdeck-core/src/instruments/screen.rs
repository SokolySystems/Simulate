//! One flat-screen path for the frame bundle and on-demand EFB rendering.
use super::{DesignFrame, FlightDeckError, HudContext, InstrumentSuite, PanelData, ScreenView};
use indicate_instrument_hmd::draw_screen_glance;
use indicate_instrument_hud::draw_hud;

impl InstrumentSuite {
    pub(super) fn draw_screen(
        &mut self,
        data: &PanelData,
        context: &HudContext,
        frame: DesignFrame,
    ) -> Result<Vec<u8>, FlightDeckError> {
        let view = self.screen.update(context.projection.value.body_from_view);
        self.write_2d_scene("hud", |writer| {
            match view {
                ScreenView::Forward => draw_hud(data, context, None, frame, writer),
                ScreenView::Glance => draw_screen_glance(data, None, frame, writer),
            }
            .map_err(|error| format!("{error:?}"))
        })
    }
}

#[cfg(test)]
mod tests;
