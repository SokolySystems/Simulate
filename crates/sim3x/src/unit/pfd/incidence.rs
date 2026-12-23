//! The angle of attack beside the aircraft symbol.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::suite::flight::INCIDENCE;

use super::super::act::Act;
use super::super::style::flash;
use super::Scene;

/// Steps of the gauge, the lowest first: how each is drawn, and its colour.
const STEPS: [(Step, Rgba8); 10] = [
    (Step::Bar, Theme::GREEN),
    (Step::Bar, Theme::GREEN),
    (Step::Bar, Theme::GREEN),
    (Step::Split, Theme::GREEN),
    (Step::Bar, Theme::YELLOW),
    (Step::Split, Theme::YELLOW),
    (Step::Chevron, Theme::YELLOW),
    (Step::Chevron, Theme::YELLOW),
    (Step::Chevron, Theme::RED),
    (Step::Chevron, Theme::RED),
];
/// The step the best angle for an approach is at, counted from the lowest.
const TARGET: u8 = 3;
/// Pixels from one step to the next.
const STEP_PX: f32 = 8.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Bar,
    /// A bar with room in its middle.
    Split,
    Chevron,
}

/// How many steps show at the angle `aoa`, a share of that of the stall. None do below
/// the least angle that is shown.
pub(super) fn steps(aoa: f64) -> usize {
    let marks = [
        (INCIDENCE.visible, 1.0),
        (INCIDENCE.approach, 4.0),
        (INCIDENCE.caution, 7.0),
        (INCIDENCE.stall, 10.0),
    ];
    if aoa < INCIDENCE.visible {
        return 0;
    }
    let between = marks.iter().zip(marks.iter().skip(1));
    let found = between.map(|(low, high)| (*low, *high));
    let found = found.filter(|((from, _), (to, _))| (*from..*to).contains(&aoa));
    let mut steps = found
        .map(|((from, least), (to, most))| least + (most - least) * (aoa - from) / (to - from));
    steps.next().unwrap_or(10.0) as usize
}

/// The gauge, when the aircraft has the probe and the angle is one to be shown.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let Some(aoa) = scene.suite.sensed.air.and_then(|air| air.aoa) else {
        return;
    };
    let shown = steps(aoa);
    if shown == 0 {
        return;
    }
    let centre = scene.at.centre;
    let plate = Rect::new(centre.x - 100.0, centre.y - 73.0, 38.0, 97.0);
    ui.canvas.fill(plate, Rgba8::rgba(0, 0, 0, 120));
    let middle = plate.centre().x;
    let height = |index: u8| plate.bottom() - 9.0 - f32::from(index) * STEP_PX;
    let stalling = aoa >= INCIDENCE.stall;
    for (index, (step, colour)) in (0_u8..).zip(STEPS).take(shown) {
        if stalling && colour == Theme::RED && !flash(scene.now_s * 2.0) {
            continue;
        }
        draw_step(ui, pt(middle, height(index)), step, colour);
    }
    let target = pt(middle, height(TARGET));
    ui.canvas.ring(target, 4.0, 2.0, Theme::GREEN);
    ui.canvas.disc(target, 1.2, Theme::GREEN);
}

fn draw_step(ui: &mut Ui<'_, '_, Act>, at: Point, step: Step, colour: Rgba8) {
    let half = 15.0;
    let mut stroke = |from: Point, to: Point| ui.canvas.edged_line(from, to, 3.4, colour);
    match step {
        Step::Bar => stroke(pt(at.x - half, at.y), pt(at.x + half, at.y)),
        Step::Split => {
            for side in [-1.0_f32, 1.0] {
                stroke(pt(at.x + side * half, at.y), pt(at.x + side * 7.5, at.y));
            }
        }
        Step::Chevron => {
            for side in [-1.0_f32, 1.0] {
                stroke(pt(at.x + side * half, at.y - 4.0), pt(at.x, at.y + 9.0));
            }
        }
    }
}
