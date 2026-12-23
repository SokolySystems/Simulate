//! The course needle and the bearing pointers.

use sim_glass::{Rgba8, Theme, Ui, pt};

use sim3x_avionics::suite::nav::{BearingSource, SourceKind, ToFrom};

use super::super::act::Act;
use super::Scene;
use super::hsi::{Card, RADIUS};

/// Pixels from the centre to full scale.
const FULL_PX: f32 = 56.0;

/// The course needle, its deviation bar and the flag that says to or from.
pub(super) fn course(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, card: &Card) {
    let cdi = &scene.suite.nav.cdi;
    let gps = cdi.kind == SourceKind::Gps;
    if gps && scene.suite.fms.leg.is_none() {
        return;
    }
    let colour = if gps { Theme::MAGENTA } else { Theme::GREEN };
    // The second receiver's needle is a double line.
    let double = matches!(
        scene.suite.nav.source,
        sim3x_avionics::suite::nav::NavSource::Vloc(1)
    );
    ui.canvas
        .ring(card.centre, 73.0, 1.5, sim_glass::Rgba8::rgb(196, 200, 204));
    ui.canvas
        .placed(card.centre, card.angle(cdi.course_deg), |c| {
            for dot in [-2.0_f32, -1.0, 1.0, 2.0] {
                c.ring(pt(dot * FULL_PX / 2.0, 0.0), 4.0, 1.5, Theme::WHITE);
            }
            let top = -RADIUS + 14.0;
            let mut stroke = |x: f32, from: f32, to: f32| {
                c.line(pt(x, from), pt(x, to), 6.5, Theme::BLACK);
                c.line(pt(x, from), pt(x, to), 4.5, colour);
            };
            let beside: &[f32] = if double { &[-3.5, 3.5] } else { &[0.0] };
            for x in beside {
                stroke(*x, top + 18.0, -58.0);
                stroke(*x, 58.0, -top);
            }
            let head = [pt(0.0, top), pt(-11.0, top + 24.0), pt(11.0, top + 24.0)];
            c.edged_polygon(&head, colour, 1.0, Theme::BLACK);
            if let Some(right) = cdi.right {
                let x = (right as f32).clamp(-1.05, 1.05) * FULL_PX;
                for beside in beside {
                    c.line(
                        pt(x + beside, -53.0),
                        pt(x + beside, 53.0),
                        6.5,
                        Theme::BLACK,
                    );
                    c.line(pt(x + beside, -53.0), pt(x + beside, 53.0), 4.5, colour);
                }
            }
            if let (Some(flag), Some(_)) = (cdi.flag, cdi.right) {
                let up = if flag == ToFrom::To { -1.0 } else { 1.0 };
                let y = up * 32.0;
                let shape = [
                    pt(0.0, y + up * 13.0),
                    pt(-10.0, y - up * 8.0),
                    pt(10.0, y - up * 8.0),
                ];
                c.edged_polygon(&shape, colour, 1.0, Theme::BLACK);
            }
        });
}

/// The two bearing pointers: one line for the first, a double line for the second.
pub(super) fn bearings(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, card: &Card) {
    let nav = &scene.suite.nav;
    for (index, (source, bearing)) in nav.bearing_sources.iter().zip(&nav.bearings).enumerate() {
        let (true, Some(deg)) = (*source != BearingSource::Off, bearing.bearing_deg) else {
            continue;
        };
        ui.canvas.placed(card.centre, card.angle(deg), |c| {
            pointer(c, index == 1, Theme::CYAN);
        });
    }
}

/// A bearing pointer along the card's radius, its head up.
fn pointer(c: &mut sim_glass::Canvas<'_>, double: bool, colour: Rgba8) {
    let (inner, outer) = (76.0, RADIUS - 5.0);
    if double {
        for x in [-4.0, 4.0] {
            c.line(pt(x, -inner), pt(x, -outer + 14.0), 2.0, colour);
            c.line(pt(x, inner), pt(x, outer), 2.0, colour);
        }
        let head = [
            pt(-11.0, -outer + 14.0),
            pt(0.0, -outer),
            pt(11.0, -outer + 14.0),
        ];
        c.path(&head, 2.0, colour);
    } else {
        c.line(pt(0.0, -inner), pt(0.0, -outer), 2.0, colour);
        c.line(pt(0.0, inner), pt(0.0, outer), 2.0, colour);
        let head = [
            pt(-9.0, -outer + 13.0),
            pt(0.0, -outer),
            pt(9.0, -outer + 13.0),
        ];
        c.path(&head, 2.0, colour);
    }
}
