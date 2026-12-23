//! The command bars of the flight director.

use sim_glass::{Theme, Ui, pt};

use super::super::act::Act;
use super::attitude::Horizon;
use super::{PX_PER_DEG, Scene};

/// Pixels a degree of commanded bank moves the vertical bar of a dual cue.
const ROLL_BAR_PX: f32 = 3.2;

/// Draws the bars: solid with the autopilot engaged, hollow when the pilot flies them.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, horizon: &Horizon) {
    let afcs = &scene.suite.afcs;
    let Some(asked) = afcs.commands else { return };
    let up = (asked.pitch_deg as f32 - horizon.pitch) * PX_PER_DEG;
    let up = up.clamp(-110.0, 110.0);
    let bank = asked.roll_deg as f32 - horizon.roll;
    let centre = horizon.centre;
    let dark = sim_glass::Rgba8::rgb(110, 16, 110);
    if scene.suite.settings.pfd.dual_cue {
        let x = centre.x + (bank * ROLL_BAR_PX).clamp(-80.0, 80.0);
        let y = centre.y - up;
        ui.canvas.edged_line(
            pt(centre.x - 66.0, y),
            pt(centre.x + 66.0, y),
            4.0,
            Theme::MAGENTA,
        );
        ui.canvas.edged_line(
            pt(x, centre.y - 66.0),
            pt(x, centre.y + 66.0),
            4.0,
            Theme::MAGENTA,
        );
        return;
    }
    ui.canvas
        .placed(pt(centre.x, centre.y - up), bank.to_radians(), |canvas| {
            for side in [-1.0_f32, 1.0] {
                let x = |dx: f32| side * dx;
                let face = [
                    pt(0.0, 0.0),
                    pt(x(98.0), 28.0),
                    pt(x(108.0), 17.0),
                    pt(x(100.0), 11.0),
                ];
                let end = [pt(x(98.0), 28.0), pt(x(108.0), 17.0), pt(x(104.0), 30.0)];
                if afcs.engaged {
                    canvas.edged_polygon(&face, Theme::MAGENTA, 1.0, Theme::BLACK);
                    canvas.edged_polygon(&end, dark, 1.0, Theme::BLACK);
                } else {
                    canvas.outline(&face, 5.0, Theme::with_alpha(Theme::BLACK, 170));
                    canvas.outline(&face, 2.5, Theme::MAGENTA);
                }
            }
        });
}
