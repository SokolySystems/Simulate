//! What is outside, behind the instruments: the ground's towers, airports and dangers,
//! the traffic, the gates of the plan and the flight path.

mod ground;
mod runways;

use sim_glass::{LayerId, Point, Rgba8, Theme, Ui, pt};

use sim3x_avionics::earth::{FEET_PER_NM, LatLon};
use sim3x_avionics::suite::hazards::{Threat, TrafficTrack};

use super::super::act::Act;
use super::eye::Eye;
use super::{Scene, pathways};

/// Traffic nearer than this is not shown: its symbol would hide what is ahead, feet.
const TOO_NEAR_FT: f64 = 250.0;
/// Most traffic shown.
const TRAFFIC: usize = 30;
/// The least ground speed that has a flight path, knots.
const MOVING_KT: f64 = 30.0;

/// Draws it, the farthest first.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let pfd = &scene.suite.settings.pfd;
    ui.canvas.layer(LayerId::Attitude);
    if pfd.synthetic_vision {
        ground::draw(ui, scene, eye);
        runways::draw(ui, scene, eye);
        ground::signs(ui, scene, eye);
    }
    if super::unusual(scene.suite) {
        return;
    }
    if pfd.pathways {
        pathways::draw(ui, scene, eye);
    }
    if pfd.traffic {
        traffic(ui, scene, eye);
    }
}

fn traffic(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let near = |track: &&TrafficTrack| {
        track.threat != Threat::Ground && track.distance_nm * FEET_PER_NM >= TOO_NEAR_FT
    };
    let tracks = scene
        .suite
        .hazards
        .traffic
        .iter()
        .filter(near)
        .take(TRAFFIC);
    // The most threatening are the first, and drawn over the others.
    for track in tracks.collect::<Vec<_>>().into_iter().rev() {
        let Some(at) = place_of(track, eye) else {
            continue;
        };
        let half = (12.0 / track.distance_nm.max(0.5)).clamp(4.0, 16.0) as f32;
        if track.threat == Threat::Alert {
            ui.canvas.disc(at, half + 1.0, Theme::BLACK);
            ui.canvas.disc(at, half, Theme::YELLOW);
            continue;
        }
        let corners = |half: f32| {
            [
                pt(at.x, at.y - half),
                pt(at.x + half, at.y),
                pt(at.x, at.y + half),
                pt(at.x - half, at.y),
            ]
        };
        let edged = corners(half + 1.0);
        ui.canvas
            .edged_polygon(&edged, Theme::WHITE, 1.0, Theme::BLACK);
        if track.threat != Threat::Near {
            ui.canvas.polygon(&corners(half * 0.55), Theme::BLACK);
        }
    }
}

/// Where a track appears; nowhere when its altitude is not known.
pub(super) fn place_of(track: &TrafficTrack, eye: &Eye) -> Option<Point> {
    let up = Eye::up_deg(track.distance_nm, track.above_ft?);
    eye.sight(eye.right_deg(track.bearing_deg), up)
}

/// The flight path marker: a ring with wings and a fin where the aircraft is going.
pub(super) fn flight_path(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: &Eye) {
    let shown = scene.suite.settings.pfd.flight_path_marker;
    let fix = scene.suite.sensed.gps.filter(|_| shown);
    let Some(fix) = fix.filter(|fix| fix.ground_speed_kt > MOVING_KT) else {
        return;
    };
    let along_fpm = fix.ground_speed_kt * FEET_PER_NM / 60.0;
    let up = (fix.vertical_fpm / along_fpm).atan().to_degrees();
    let right = eye.right_deg(fix.track_deg).clamp(-14.0, 14.0);
    let Some(at) = eye.sight(right, up) else {
        return;
    };
    let strokes = [
        (pt(at.x - 21.0, at.y), pt(at.x - 9.0, at.y)),
        (pt(at.x + 9.0, at.y), pt(at.x + 21.0, at.y)),
        (pt(at.x, at.y - 18.0), pt(at.x, at.y - 9.0)),
    ];
    ui.canvas.clipped(scene.at.between_tapes(), |c| {
        c.ring(at, 9.0, 5.0, Theme::with_alpha(Theme::BLACK, 170));
        c.ring(at, 9.0, 2.5, Theme::GREEN);
        for (a, b) in strokes {
            c.edged_line(a, b, 2.5, Theme::GREEN);
        }
    });
}

/// A patch of the ground round `at`, `radius_nm` wide, as it appears.
fn patch(scene: &Scene<'_>, eye: &Eye, at: LatLon, radius_nm: f64) -> Option<Vec<Point>> {
    (0..12_u8)
        .map(|point| {
            let edge = at.moved(f64::from(point) * 30.0, radius_nm);
            eye.place(edge, scene.db.terrain_ft(edge)?)
        })
        .collect()
}

/// The colour of a danger ahead.
fn danger(level: sim3x_avionics::suite::alerts::AlertLevel) -> Rgba8 {
    if level == sim3x_avionics::suite::alerts::AlertLevel::Warning {
        Theme::RED
    } else {
        Theme::YELLOW
    }
}
