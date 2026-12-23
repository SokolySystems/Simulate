//! Chevrons on the pitch scale that point back to the horizon.

use sim_glass::{Rect, Rgba8, Theme, Ui};

use super::super::act::Act;
use super::Scene;
use super::attitude::Horizon;

/// Pitches the red chevrons begin at, degrees: above the horizon and below it.
const RED: [f32; 2] = [50.0, -30.0];
/// Pitches the yellow ones of envelope protection begin at.
const YELLOW: [f32; 2] = [14.0, -10.0];
/// From one chevron to the next, and how much of that one takes, degrees.
const APART: f32 = 10.0;
const TALL: f32 = 8.0;
/// Half its width at the open end and how wide its strokes are, degrees.
const HALF: f32 = 2.6;
const STROKE: f32 = 1.3;

/// The red chevrons, painted on the scale for good, and the yellow ones that show that
/// envelope protection pushes the nose back.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, horizon: &Horizon) {
    let round = Rect::centred(horizon.centre, 172.0, 172.0);
    let push = scene.suite.afcs.protection.push().pitch;
    ui.canvas.clipped(round, |c| {
        let mut row = |from: f32, count: u8, colour: Rgba8| {
            for index in 0..count {
                let tip = from + from.signum() * APART * f32::from(index);
                if (tip - horizon.pitch).abs() < 2.0 * APART {
                    chevron(c, horizon, tip, colour);
                }
            }
        };
        for from in RED {
            row(from, 5, Theme::RED);
        }
        // The nose is pushed toward what lies between the limits.
        if let Some(toward) = push.map(|push| push.toward_deg) {
            let [up, down] = YELLOW;
            let low = f64::from(horizon.pitch) < toward;
            row(if low { down } else { up }, 2, Theme::YELLOW);
        }
    });
}

/// One chevron, its tip at the pitch `tip` and toward the horizon.
fn chevron(c: &mut sim_glass::Canvas<'_>, horizon: &Horizon, tip: f32, colour: Rgba8) {
    let away = tip.signum();
    let open = tip + away * TALL;
    for side in [-1.0_f32, 1.0] {
        let leg = [
            horizon.place(0.0, tip),
            horizon.place(side * HALF, open),
            horizon.place(side * (HALF - STROKE), open),
            horizon.place(0.0, tip + away * TALL * STROKE / HALF),
        ];
        c.polygon(&leg, colour);
    }
}
