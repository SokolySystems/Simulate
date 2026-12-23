//! The net over the terrain, dangerous ground, towers and the signs of airports.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::suite::hazards::HazardKind;

use super::super::super::act::Act;
use super::super::super::style::bold;
use super::super::super::symbols;
use super::super::Scene;
use super::super::eye::Eye;
use super::{danger, patch};

/// Distances at which an airport's sign comes, bears its name, and goes, nautical miles.
const SIGN_NM: [f64; 3] = [15.0, 8.0, 4.5];
/// Height of a sign's pole, pixels.
const POLE_PX: f32 = 42.0;
/// Radius of the ground marked as dangerous, nautical miles.
const DANGER_NM: f64 = 0.25;
/// A tower this near the place of an alert is what the alert is about, nautical miles.
const SAME_NM: f64 = 0.1;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    net(ui, scene, eye);
    let alert = scene.suite.hazards.terrain;
    if let Some(alert) = alert.filter(|alert| alert.kind == HazardKind::Terrain)
        && let Some(ground) = alert.at.and_then(|at| patch(scene, eye, at, DANGER_NM))
    {
        let colour = danger(alert.level);
        ui.canvas.polygon(&ground, Theme::with_alpha(colour, 120));
        ui.canvas.outline(&ground, 2.0, colour);
    }
    towers(ui, scene, eye);
}

/// Meridians and parallels, a minute apart.
fn net(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let faint = Rgba8::rgba(10, 14, 10, 90);
    let view = scene.at.area.inset(-40.0);
    for line in scene.cache.ahead.lines() {
        let mut run: Vec<Point> = Vec::new();
        for knot in line {
            let at = eye
                .place(knot.at, knot.ground_ft)
                .filter(|at| knot.seen && view.contains(*at));
            if let Some(at) = at {
                run.push(at);
                continue;
            }
            stroke(ui, &run, faint);
            run.clear();
        }
        stroke(ui, &run, faint);
    }
}

fn stroke(ui: &mut Ui<'_, '_, Act>, run: &[Point], colour: Rgba8) {
    if run.len() > 1 {
        ui.canvas.path(run, 1.2, colour);
    }
}

/// The towers, the farthest first. One is coloured only while an alert is about it.
fn towers(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let alert = scene.suite.hazards.terrain;
    let alert = alert.filter(|alert| alert.kind == HazardKind::Obstacle);
    for tower in scene.cache.ahead.towers.iter().rev() {
        let foot = eye.place(tower.at, tower.top_msl_ft - tower.height_ft);
        let (Some(foot), Some(top)) = (foot, eye.place(tower.at, tower.top_msl_ft)) else {
            continue;
        };
        if !scene.at.area.contains(foot) && !scene.at.area.contains(top) {
            continue;
        }
        let about = alert.filter(|alert| {
            let same = |at| tower.at.distance_nm(at) < SAME_NM;
            alert.at.is_some_and(same)
        });
        let colour = about.map_or(Theme::WHITE, |alert| danger(alert.level));
        let high = (foot.y - top.y).hypot(foot.x - top.x).max(7.0);
        symbols::tower(ui.canvas, foot, high, eye.roll_rad(), colour, tower.lighted);
    }
}

/// The signs of the airports: a blue board on a pole, with the name close in.
pub(super) fn signs(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let [comes, named, goes] = SIGN_NM;
    for airport in scene.cache.airports.iter().rev() {
        let nm = eye.at.distance_nm(airport.point.at);
        if !(goes..=comes).contains(&nm) {
            continue;
        }
        let known = airport.point.elevation_ft;
        let ground = known.or_else(|| scene.db.terrain_ft(airport.point.at));
        let Some(foot) = ground.and_then(|ft| eye.place(airport.point.at, ft)) else {
            continue;
        };
        if !scene.at.area.contains(foot) {
            continue;
        }
        let head = pt(foot.x, foot.y - POLE_PX);
        ui.canvas.line(foot, head, 1.5, Theme::WHITE);
        let name = if nm <= named {
            airport.point.ident.as_str()
        } else {
            ""
        };
        let style = bold(11.0, Theme::WHITE);
        let wide = (ui.canvas.width(style, name) + 8.0).max(18.0);
        let board = Rect::centred(head, wide, if name.is_empty() { 11.0 } else { 17.0 });
        let blue = Rgba8::rgb(22, 74, 150);
        ui.canvas
            .rounded(board, 1.0, Some(blue), Some((1.5, Theme::WHITE)));
        ui.canvas.text(head, style, name);
    }
}
