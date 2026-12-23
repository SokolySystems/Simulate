//! The alerts that stand over the attitude: terrain, traffic, what the autopilot cannot
//! do, and what the standby instrument disagrees about.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::suite::afcs::SpeedLimit;
use sim3x_avionics::suite::alerts::AlertLevel;
use sim3x_avionics::suite::hazards::HazardKind;

use super::super::act::Act;
use super::super::style::{bold, flash, flight};
use super::Scene;
use super::eye::Eye;

/// Seconds the word of a traffic alert flashes.
const TRAFFIC_FLASHES_S: f64 = 5.0;
/// Height of a line of what is compared.
const LINE_PX: f32 = 17.0;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: Option<&Eye>) {
    terrain(ui, scene, eye);
    traffic(ui, scene, eye);
    autopilot(ui, scene);
    if scene.suite.sensed.servos.trim_failed {
        let centre = scene.at.centre;
        let at = Rect::centred(pt(centre.x, centre.y + 88.0), 66.0, 18.0);
        plate(ui, at, [Theme::RED, Theme::WHITE], "PTRIM", 0.0);
    }
    comparator(ui, scene);
}

/// Which way to look for something that is not in view: left when negative.
fn beyond(scene: &Scene<'_>, eye: &Eye, bearing_true: f64, nm: f64, above_ft: f64) -> f64 {
    let right = eye.right_deg(bearing_true);
    let seen = eye.sight(right, Eye::up_deg(nm, above_ft));
    if seen.is_some_and(|at| scene.at.area.contains(at)) {
        0.0
    } else {
        right
    }
}

/// A plate with a word, and an arrow at the side to look to.
fn plate(ui: &mut Ui<'_, '_, Act>, at: Rect, [ground, ink]: [Rgba8; 2], word: &str, toward: f64) {
    ui.canvas.fill(at, ground);
    let shift = if toward == 0.0 { 0.0 } else { 9.0 };
    let side = toward.signum() as f32;
    let middle = at.centre();
    ui.canvas
        .text(pt(middle.x - side * shift, middle.y), bold(11.5, ink), word);
    if toward != 0.0 {
        let tip = pt(middle.x + side * (at.w / 2.0 - 5.0), middle.y);
        arrow(ui, tip, pt(side, 0.0), ink);
    }
}

/// An arrow whose tip is at `tip` and that points along `way`.
fn arrow(ui: &mut Ui<'_, '_, Act>, tip: Point, way: Point, colour: Rgba8) {
    let along = |back: f32, aside: f32| {
        pt(
            tip.x - way.x * back - way.y * aside,
            tip.y - way.y * back + way.x * aside,
        )
    };
    ui.canvas
        .line(along(5.0, 0.0), along(14.0, 0.0), 4.0, colour);
    ui.canvas
        .polygon(&[tip, along(7.0, 6.0), along(7.0, -6.0)], colour);
}

/// Upper left: what the ground or an obstacle threatens, or that nothing watches them.
fn terrain(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: Option<&Eye>) {
    let centre = scene.at.centre;
    let at = Rect::centred(pt(centre.x - 98.0, scene.at.area.y + 40.0), 118.0, 18.0);
    let Some(alert) = scene.suite.hazards.terrain else {
        // The ground is watched from a known position over known ground.
        let fix = scene.suite.sensed.gps;
        if fix.and_then(|fix| scene.db.terrain_ft(fix.at)).is_none() {
            plate(ui, at, [Theme::BLACK, Theme::YELLOW], "TAWS N/A", 0.0);
        }
        return;
    };
    let colours = if alert.level == AlertLevel::Warning {
        [Theme::RED, Theme::WHITE]
    } else {
        [Theme::YELLOW, Theme::BLACK]
    };
    let word = match alert.kind {
        HazardKind::Obstacle => "OBSTACLE",
        HazardKind::Terrain | HazardKind::DescentRate => "TERRAIN",
    };
    let toward = alert.at.zip(eye).map_or(0.0, |(place, eye)| {
        let ground = scene.db.terrain_ft(place).unwrap_or(eye.altitude_ft);
        look_to(scene, eye, place, ground)
    });
    plate(ui, at, colours, word, toward);
}

fn look_to(scene: &Scene<'_>, eye: &Eye, place: LatLon, altitude_ft: f64) -> f64 {
    let (bearing, nm) = (eye.at.course_deg(place), eye.at.distance_nm(place));
    beyond(scene, eye, bearing, nm, altitude_ft - eye.altitude_ft)
}

/// Upper right: traffic that is dangerously near. The word flashes first and then stays.
fn traffic(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: Option<&Eye>) {
    let Some(track) = scene.suite.hazards.traffic_alert() else {
        return;
    };
    let since = scene.traffic_since_s.map_or(0.0, |at| scene.now_s - at);
    if since < TRAFFIC_FLASHES_S && !flash(scene.now_s) {
        return;
    }
    let centre = scene.at.centre;
    let at = Rect::centred(pt(centre.x + 98.0, scene.at.area.y + 40.0), 106.0, 18.0);
    let toward = eye.map_or(0.0, |eye| {
        let above = track.above_ft.unwrap_or(0.0);
        beyond(scene, eye, track.bearing_deg, track.distance_nm, above)
    });
    plate(ui, at, [Theme::YELLOW, Theme::BLACK], "TRAFFIC", toward);
}

/// Which way the pilot must trim for the autopilot, up when positive.
fn trim_needed(suite: &Suite) -> Option<f32> {
    let effort = suite.sensed.servos.pitch_effort;
    let told = suite.afcs.engaged && effort.abs() > 0.8;
    told.then(|| effort.signum() as f32)
}

/// What keeps the autopilot from flying what it was asked to.
fn autopilot(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let centre = scene.at.centre;
    let limit = suite.afcs.limit.map(|limit| match limit {
        SpeedLimit::Minimum => "MIN SPEED",
        SpeedLimit::Maximum => "MAX SPEED",
    });
    if let Some(text) = limit {
        if flash(scene.now_s) {
            let plate = Rect::centred(pt(centre.x, centre.y - 58.0), 130.0, 22.0);
            ui.canvas.fill(plate, Theme::BLACK);
            ui.canvas
                .text(plate.centre(), bold(14.0, Theme::YELLOW), text);
        }
        return;
    }
    let Some(up) = trim_needed(suite) else { return };
    let plate = Rect::centred(pt(centre.x, centre.y + 66.0), 140.0, 20.0);
    ui.canvas.fill(plate, Theme::YELLOW);
    let word = if up > 0.0 { "TRIM UP" } else { "TRIM DOWN" };
    let middle = plate.centre();
    ui.canvas.text(middle, bold(12.5, Theme::BLACK), word);
    for side in [-1.0_f32, 1.0] {
        let tip = pt(middle.x + side * 59.0, middle.y - up * 7.0);
        arrow(ui, tip, pt(0.0, -up), Theme::BLACK);
    }
}

/// Lower right: what the standby instrument contradicts, and what cannot be compared.
fn comparator(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let status = &scene.suite.status;
    let contradicted = status.miscompares.iter();
    let contradicted = contradicted.map(|name| (format!("{name} MISCOMP"), Theme::YELLOW));
    let alone = status.uncompared.iter();
    let alone = alone.map(|name| (format!("{name} NO COMP"), Theme::WHITE));
    let lines: Vec<(String, Rgba8)> = contradicted.chain(alone).collect();
    if lines.is_empty() {
        return;
    }
    let area = scene.at.area;
    let height = lines.len() as f32 * LINE_PX + 8.0;
    let top = area.bottom() - height - 34.0;
    let window = Rect::new(area.right() - 124.0, top, 118.0, height);
    ui.canvas.fill(window, Theme::BLACK);
    ui.canvas.frame(window, 1.5, Theme::EDGE);
    for (index, (text, colour)) in lines.iter().enumerate() {
        let y = window.y + 4.0 + (index as f32 + 0.5) * LINE_PX;
        let style = flight(9.5, *colour).left();
        ui.canvas.text(pt(window.x + 7.0, y), style, text);
    }
}
