//! The slip ball, the lateral deviation beneath it, and the alerts beside the attitude.

use sim_glass::{LayerId, Rect, Theme, Ui, pt};

use sim3x_avionics::suite::afcs::SpeedLimit;
use sim3x_avionics::suite::nav::{SourceKind, ToFrom};

use super::super::act::Act;
use super::super::style::{PLATE, bold, flash};
use super::Scene;

/// Pixels the ball moves for a tenth of a g.
const BALL_PX: f32 = 38.0;

/// Draws them.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    ui.canvas.layer(LayerId::Tapes);
    let centre = scene.at.centre;
    if let Some(attitude) = scene.suite.sensed.attitude {
        let plate = Rect::centred(pt(centre.x, centre.y + 112.0), 160.0, 26.0);
        ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
        // The ball swings away from the acceleration it feels.
        let swing = (-attitude.lateral_g as f32 * 10.0 * BALL_PX).clamp(-64.0, 64.0);
        let ball = pt(centre.x + swing, plate.centre().y);
        ui.canvas
            .disc(ball, 11.0, sim_glass::Rgba8::rgb(168, 170, 172));
        ui.canvas
            .disc(pt(ball.x - 1.5, ball.y - 1.5), 8.0, Theme::WHITE);
        for side in [-14.0, 14.0] {
            ui.canvas.line(
                pt(centre.x + side, plate.y + 2.0),
                pt(centre.x + side, plate.bottom() - 2.0),
                2.0,
                Theme::WHITE,
            );
        }
    }
    if scene.suite.settings.pfd.lateral_deviation {
        lateral(ui, scene);
    }
    ui.canvas.layer(LayerId::Annunciation);
    alerts(ui, scene);
}

/// The course deviation again, where the eyes are.
fn lateral(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let cdi = &scene.suite.nav.cdi;
    let Some(right) = cdi.right else { return };
    let centre = pt(scene.at.centre.x, scene.at.centre.y + 141.0);
    let plate = Rect::centred(centre, 178.0, 18.0);
    ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
    for dot in [-2.0_f32, -1.0, 1.0, 2.0] {
        let at = pt(centre.x + dot * 36.0, centre.y);
        ui.canvas.ring(at, 4.0, 1.5, Theme::WHITE);
    }
    let x = centre.x + (right as f32).clamp(-1.1, 1.1) * 72.0;
    let colour = if cdi.kind == SourceKind::Gps {
        Theme::MAGENTA
    } else {
        Theme::GREEN
    };
    let up = if cdi.flag == Some(ToFrom::From) {
        -8.0
    } else {
        8.0
    };
    let tip = [
        pt(x, centre.y - up),
        pt(x + 8.0, centre.y + up),
        pt(x - 8.0, centre.y + up),
    ];
    ui.canvas.edged_polygon(&tip, colour, 1.0, Theme::BLACK);
}

/// Terrain and traffic, and what the autopilot cannot do, over the attitude.
fn alerts(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let centre = scene.at.centre;
    let top = scene.at.area.y + 40.0;
    if let Some(alert) = suite.hazards.terrain {
        let warning = alert.level == sim3x_avionics::suite::alerts::AlertLevel::Warning;
        let (ground, letters) = if warning {
            (Theme::RED, Theme::WHITE)
        } else {
            (Theme::YELLOW, Theme::BLACK)
        };
        let plate = Rect::centred(pt(centre.x - 98.0, top), 118.0, 18.0);
        ui.canvas.fill(plate, ground);
        let text = match (warning, alert.kind) {
            (true, _) => "PULL UP",
            (_, sim3x_avionics::suite::hazards::HazardKind::Terrain) => "TERRAIN",
            (_, sim3x_avionics::suite::hazards::HazardKind::Obstacle) => "OBSTACLE",
            (_, sim3x_avionics::suite::hazards::HazardKind::DescentRate) => "SINK RATE",
        };
        ui.canvas.text(plate.centre(), bold(11.0, letters), text);
    }
    if suite.hazards.traffic_alert().is_some() {
        let plate = Rect::centred(pt(centre.x + 98.0, top), 106.0, 18.0);
        ui.canvas.fill(plate, Theme::YELLOW);
        ui.canvas
            .text(plate.centre(), bold(11.0, Theme::BLACK), "TRAFFIC");
    }
    let effort = suite.sensed.servos.pitch_effort;
    let told = match suite.afcs.limit {
        Some(SpeedLimit::Minimum) => Some("MIN SPEED"),
        Some(SpeedLimit::Maximum) => Some("MAX SPEED"),
        None if suite.afcs.engaged && effort > 0.8 => Some("TRIM UP"),
        None if suite.afcs.engaged && effort < -0.8 => Some("TRIM DOWN"),
        None => None,
    };
    if let Some(text) = told.filter(|_| flash(scene.now_s)) {
        let plate = Rect::centred(pt(centre.x, centre.y - 58.0), 130.0, 22.0);
        ui.canvas.fill(plate, Theme::BLACK);
        ui.canvas
            .text(plate.centre(), bold(14.0, Theme::YELLOW), text);
    }
}
