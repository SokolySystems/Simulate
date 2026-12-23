//! The roll scale and the limits of envelope protection on it.

use sim_glass::{Point, Rgba8, Theme, Ui, polar};

use sim3x_avionics::Suite;

use super::super::act::Act;
use super::Scene;

/// Radius of the scale.
const RADIUS: f32 = 127.0;

/// The scale and its pointer, with the wings `roll` degrees right down.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, roll: f32) {
    let pfd = &scene.suite.settings.pfd;
    let centre = scene.at.centre;
    // The scale turns with the sky, or stays while its pointer does.
    let scale_deg = if pfd.sky_pointer { 0.0 } else { -roll };
    let at = |deg: f32, radius: f32| polar(centre, radius, (scale_deg + deg).to_radians());
    let canvas = &mut *ui.canvas;
    canvas.arc(
        centre,
        RADIUS,
        [(scale_deg - 60.0).to_radians(), 120.0_f32.to_radians()],
        2.0,
        Theme::WHITE,
    );
    for mark in [10.0_f32, 20.0, 30.0, 45.0, 60.0] {
        let long = if mark == 30.0 || mark == 60.0 {
            18.0
        } else {
            9.0
        };
        for deg in [-mark, mark] {
            canvas.line(at(deg, RADIUS), at(deg, RADIUS + long), 2.0, Theme::WHITE);
        }
    }
    let triangle = |deg: f32, tip: f32, base: f32, half: f32, turn: f32| {
        let angle = (turn + deg).to_radians();
        let foot = polar(centre, base, angle);
        let side = |s: f32| polar(foot, half, angle + s * std::f32::consts::FRAC_PI_2);
        [polar(centre, tip, angle), side(1.0), side(-1.0)]
    };
    let zero = triangle(0.0, RADIUS + 1.0, RADIUS + 16.0, 8.0, scale_deg);
    canvas.polygon(&zero, Theme::WHITE);
    let pointer_deg = if pfd.sky_pointer { -roll } else { 0.0 };
    let pointer = triangle(0.0, RADIUS - 1.0, RADIUS - 16.0, 8.0, pointer_deg);
    canvas.polygon(&pointer, Theme::WHITE);
    // The marks that depend on the bank mean nothing while it is not known.
    if scene.suite.sensed.attitude.is_none() {
        return;
    }
    if let (true, Some(tas)) = (pfd.standard_rate, scene.suite.flight.tas_kt) {
        // Bank of a three-degree-a-second turn at this speed.
        let bank = (tas.max(40.0) * 0.002_746).atan().to_degrees() as f32;
        for deg in [-bank, bank] {
            let mark = triangle(deg, RADIUS + 1.0, RADIUS + 12.0, 6.0, scale_deg);
            canvas.polygon(&mark, Theme::GREEN);
        }
    }
    let protection = &scene.suite.afcs.protection;
    if protection.armed && protection.enabled {
        limits(ui, scene, &at);
    }
}

/// Where the double bars of envelope protection stand, and whether it is pushing: at the
/// bank it starts to push at, and both at the bank it lets go at while it does.
pub(super) fn limit_deg(suite: &Suite) -> (f64, bool) {
    let [on, off] = suite.aircraft.autopilot.protected_bank_deg;
    let pushing = suite.afcs.protection.push().roll.is_some();
    (if pushing { off } else { on }, pushing)
}

fn limits(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, at: &impl Fn(f32, f32) -> Point) {
    let (bank, pushing) = limit_deg(scene.suite);
    let colour: Rgba8 = if pushing { Theme::YELLOW } else { Theme::GREEN };
    for side in [-1.0_f32, 1.0] {
        for apart in [-1.6_f32, 1.6] {
            let deg = bank as f32 * side + apart;
            let (from, to) = (at(deg, RADIUS - 11.0), at(deg, RADIUS + 18.0));
            ui.canvas.edged_line(from, to, 3.0, colour);
        }
    }
}
