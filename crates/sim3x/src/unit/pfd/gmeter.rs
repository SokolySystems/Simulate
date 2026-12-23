//! The accelerometer that takes the compass's place at unusual loads.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, Select};

use super::super::act::Act;
use super::super::style::flight;

/// Ends of the scale, g.
const SCALE: [f64; 2] = [-3.0, 6.0];
/// The dial's sweep, degrees clockwise from straight up.
const SWEEP: [f32; 2] = [-140.0, 140.0];

fn angle(g: f64) -> f32 {
    let [low, high] = SCALE;
    let share = ((g - low) / (high - low)).clamp(0.0, 1.0) as f32;
    (SWEEP[0] + (SWEEP[1] - SWEEP[0]) * share).to_radians()
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, centre: Point, radius: f32) {
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas
        .disc(centre, radius, sim_glass::Rgba8::rgba(0, 0, 0, 150));
    ui.canvas.ring(centre, radius, 2.0, Theme::EDGE);
    // Limits of the normal category.
    let arc = |c: &mut sim_glass::Canvas<'_>, from: f64, to: f64, colour| {
        let start = angle(from);
        c.arc(
            centre,
            radius - 7.0,
            [start, angle(to) - start],
            7.0,
            colour,
        );
    };
    arc(ui.canvas, -1.52, 3.8, Theme::GREEN);
    arc(ui.canvas, 3.8, 6.0, Theme::RED);
    arc(ui.canvas, -3.0, -1.52, Theme::RED);
    for half in -6..=12_i8 {
        let g = f64::from(half) / 2.0;
        let whole = half % 2 == 0;
        let inner = radius - if whole { 24.0 } else { 17.0 };
        ui.canvas.line(
            polar(centre, radius - 11.0, angle(g)),
            polar(centre, inner, angle(g)),
            2.0,
            Theme::WHITE,
        );
        if whole {
            let style = flight(radius * 0.105, Theme::WHITE).of(GroupId::Dynamics);
            ui.canvas.text(
                polar(centre, radius - 37.0, angle(g)),
                style,
                &format!("{g:.0}"),
            );
        }
    }
    if let Some([least, most]) = suite.flight.g_extremes {
        for g in [least, most] {
            let tip = polar(centre, radius - 12.0, angle(g));
            let base = polar(centre, radius + 3.0, angle(g));
            let side = |s: f32| polar(base, 7.0, angle(g) + s * std::f32::consts::FRAC_PI_2);
            ui.canvas.edged_polygon(
                &[tip, side(1.0), side(-1.0)],
                Theme::CYAN,
                1.0,
                Theme::BLACK,
            );
        }
    }
    ui.canvas.text(
        pt(centre.x, centre.y - 26.0),
        flight(11.0, Theme::WHITE),
        "G",
    );
    if let Some(attitude) = suite.sensed.attitude {
        let tip = polar(centre, radius - 14.0, angle(attitude.normal_g));
        ui.canvas.line(centre, tip, 5.0, Theme::BLACK);
        ui.canvas.line(centre, tip, 3.0, Theme::WHITE);
        ui.canvas.disc(centre, 6.0, Theme::WHITE);
        let text = format!("{:+.1}", attitude.normal_g);
        ui.canvas.text(
            pt(centre.x, centre.y + radius * 0.62),
            flight(15.0, Theme::WHITE).of(GroupId::Dynamics),
            &text,
        );
    }
    ui.hit(
        Rect::centred(centre, radius * 1.8, radius * 1.8),
        Act::Send(Command::Select(Select::ResetG)),
    );
}
