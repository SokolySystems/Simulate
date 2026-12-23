//! The accelerometer that takes the compass's place at unusual loads.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;

use super::super::act::Act;
use super::super::style::flight;

/// Ends of the scale, g.
const SCALE: [f64; 2] = [-3.0, 6.0];
/// Loads the aircraft must stay between, g.
const LIMITS: [f64; 2] = [-1.52, 3.8];
/// The dial's sweep, degrees clockwise from straight up.
const SWEEP: [f32; 2] = [-140.0, 140.0];

fn angle(g: f64) -> f32 {
    let [low, high] = SCALE;
    let share = ((g - low) / (high - low)).clamp(0.0, 1.0) as f32;
    (SWEEP[0] + (SWEEP[1] - SWEEP[0]) * share).to_radians()
}

/// Draws the dial; touching it does `touched`.
pub(super) fn draw(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    centre: Point,
    radius: f32,
    touched: Act,
) {
    ui.canvas.layer(LayerId::Tapes);
    ui.canvas
        .disc(centre, radius, sim_glass::Rgba8::rgba(0, 0, 0, 150));
    let [least, most] = SCALE;
    let [negative, positive] = LIMITS;
    for [from, to] in [[least, negative], [positive, most]] {
        let start = angle(from);
        let sweep = [start, angle(to) - start];
        ui.canvas.arc(centre, radius - 7.0, sweep, 5.0, Theme::RED);
    }
    for quarter in -12..=24_i8 {
        let g = f64::from(quarter) / 4.0;
        let whole = quarter % 4 == 0;
        let (inner, wide) = if whole { (26.0, 3.0) } else { (19.0, 1.6) };
        let (from, to) = (radius - 11.0, radius - inner);
        let (from, to) = (polar(centre, from, angle(g)), polar(centre, to, angle(g)));
        ui.canvas.line(from, to, wide, Theme::WHITE);
        if whole {
            let style = flight(radius * 0.115, Theme::WHITE).of(GroupId::Dynamics);
            let at = polar(centre, radius - 39.0, angle(g));
            ui.canvas.text(at, style, &format!("{g:.0}"));
        }
    }
    if let Some(recorded) = suite.flight.g_extremes {
        for g in recorded {
            let tip = polar(centre, radius - 10.0, angle(g));
            let base = polar(centre, radius + 5.0, angle(g));
            let side = |s: f32| polar(base, 6.0, angle(g) + s * std::f32::consts::FRAC_PI_2);
            let mark = [tip, side(1.0), side(-1.0)];
            ui.canvas
                .edged_polygon(&mark, Theme::WHITE, 1.0, Theme::BLACK);
        }
    }
    let small = flight(radius * 0.092, Theme::WHITE);
    let above = pt(centre.x, centre.y - radius * 0.26);
    ui.canvas.text(above, small, "G UNITS");
    let below = pt(centre.x, centre.y + radius * 0.72);
    ui.canvas.text(below, small, "PRESS TO RESET");
    if let Some(attitude) = suite.sensed.attitude {
        let turned = angle(attitude.normal_g);
        ui.canvas.placed(centre, turned, |c| {
            let long = radius - 24.0;
            let hand = [
                pt(-3.0, 0.0),
                pt(-3.0, 10.0 - long),
                pt(0.0, -long),
                pt(3.0, 10.0 - long),
                pt(3.0, 0.0),
            ];
            c.edged_polygon(&hand, Theme::WHITE, 1.0, Theme::BLACK);
        });
    }
    ui.hit(Rect::centred(centre, radius * 1.8, radius * 1.8), touched);
}
