//! The attitude indicator.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::earth::wrap_180;
use sim3x_avionics::suite::hazards::Threat;

use super::super::act::Act;
use super::super::style::flight;
use super::{PX_PER_DEG, Scene, director, pathways};

/// Radius of the roll scale.
const ROLL_RADIUS: f32 = 127.0;
/// Farthest the pitch scale reaches from the aircraft symbol.
const LADDER_REACH: f32 = 86.0;

/// The attitude the horizon is drawn by.
#[derive(Debug, Clone, Copy)]
pub(super) struct Horizon {
    pub(super) centre: Point,
    pub(super) pitch: f32,
    pub(super) roll: f32,
}

impl Horizon {
    /// Where a direction `right_deg` of the nose and `up_deg` above the horizon appears.
    pub(super) fn place(&self, right_deg: f32, up_deg: f32) -> Point {
        let (x, y) = (right_deg * PX_PER_DEG, (self.pitch - up_deg) * PX_PER_DEG);
        let (sin, cos) = (-self.roll).to_radians().sin_cos();
        pt(
            self.centre.x + x * cos - y * sin,
            self.centre.y + x * sin + y * cos,
        )
    }
}

/// The attitude indicator, or the cross that says there is none.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let at = &scene.at;
    let round = scene.suite.settings.pfd.round_attitude && at.wide;
    let Some(attitude) = scene.suite.sensed.attitude else {
        ui.canvas.layer(LayerId::Background);
        ui.canvas.fill(at.area, Theme::BLACK);
        failed(ui, at.centre);
        return;
    };
    let horizon = Horizon {
        centre: at.centre,
        pitch: attitude.pitch_deg as f32,
        roll: attitude.roll_deg as f32,
    };
    ui.canvas.layer(LayerId::Background);
    if round {
        ui.canvas.fill(at.area, Theme::BLACK);
        ball(ui, &horizon);
    } else if !scene.terrain_drawn {
        sky_and_ground(ui, at.area, &horizon);
    }
    ui.canvas.layer(LayerId::Attitude);
    if !round {
        let far = at.area.w;
        ui.canvas.line(
            polar(horizon.place(0.0, 0.0), far, level(&horizon, -90.0)),
            polar(horizon.place(0.0, 0.0), far, level(&horizon, 90.0)),
            2.0,
            Theme::WHITE,
        );
    }
    ladder(ui, &horizon);
    if !round {
        outside(ui, scene, &horizon);
    }
    ui.canvas.layer(LayerId::Guidance);
    roll_scale(ui, scene, &horizon);
    director::draw(ui, scene, &horizon);
    symbol(ui, at.centre);
}

/// The screen angle, radians clockwise from up, of the direction `deg` from the
/// aircraft's up when the wings are level with the earth.
fn level(horizon: &Horizon, deg: f32) -> f32 {
    (deg - horizon.roll).to_radians()
}

fn failed(ui: &mut Ui<'_, '_, Act>, centre: Point) {
    ui.canvas.layer(LayerId::Failure);
    let cross = Rect::centred(centre, 250.0, 200.0);
    let corners = [
        [pt(cross.x, cross.y), pt(cross.right(), cross.bottom())],
        [pt(cross.right(), cross.y), pt(cross.x, cross.bottom())],
    ];
    for [a, b] in corners {
        ui.canvas.line(a, b, 5.0, Theme::RED);
    }
    let plate = Rect::centred(centre, 170.0, 34.0);
    ui.canvas.fill(plate, Theme::BLACK);
    ui.canvas.frame(plate, 2.0, Theme::YELLOW);
    ui.canvas
        .text(centre, flight(16.0, Theme::YELLOW), "ATTITUDE FAIL");
    ui.canvas.layer(LayerId::Annunciation);
}

/// Bands of colour between the horizon and where the colour no longer changes.
const BANDS: u8 = 30;
/// Where it no longer changes, degrees from the horizon.
const SHADED_DEG: f32 = 36.0;

fn sky_and_ground(ui: &mut Ui<'_, '_, Act>, area: Rect, horizon: &Horizon) {
    // Past the vertical the nearer horizon is behind: the bands go on over the top.
    let wide = 180.0;
    ui.canvas.clipped(area, |canvas| {
        for band in 0..=BANDS {
            let t = f32::from(band) / f32::from(BANDS);
            // Each band reaches to the far side, under the ones after it.
            let mut fill = |sign: f32, colour| {
                let corners = [
                    horizon.place(-wide, sign * t * SHADED_DEG),
                    horizon.place(wide, sign * t * SHADED_DEG),
                    horizon.place(wide, sign * 180.0),
                    horizon.place(-wide, sign * 180.0),
                ];
                canvas.polygon(&corners, colour);
            };
            fill(1.0, Theme::mix(Theme::SKY_LOW, Theme::SKY_HIGH, t));
            fill(-1.0, Theme::mix(Theme::GROUND_FAR, Theme::GROUND_NEAR, t));
        }
    });
}

/// The round attitude indicator's ball.
fn ball(ui: &mut Ui<'_, '_, Act>, horizon: &Horizon) {
    const RADIUS: f32 = 122.0;
    const POINTS: u16 = 40;
    let centre = horizon.centre;
    ui.canvas.disc(centre, RADIUS, Theme::SKY_HIGH);
    let sunk = (horizon.pitch * PX_PER_DEG).clamp(-RADIUS + 1.0, RADIUS - 1.0);
    // The ground is the part of the disc beyond the horizon's chord.
    let half = (sunk / RADIUS).acos();
    let down = std::f32::consts::PI - horizon.roll.to_radians();
    let arc: Vec<Point> = (0..=POINTS)
        .map(|step| {
            let share = f32::from(step) / f32::from(POINTS) * 2.0 - 1.0;
            polar(centre, RADIUS, down + share * half)
        })
        .collect();
    ui.canvas.polygon(&arc, Theme::GROUND_FAR);
    if let (Some(a), Some(b)) = (arc.first(), arc.last()) {
        ui.canvas.line(*a, *b, 2.0, Theme::WHITE);
    }
    ui.canvas.ring(centre, RADIUS, 3.0, Theme::EDGE);
}

/// The pitch scale: a line each five degrees, a shorter one between.
fn ladder(ui: &mut Ui<'_, '_, Act>, horizon: &Horizon) {
    let halves = |deg: f32| (deg / 2.5) as i32;
    let shown = LADDER_REACH / PX_PER_DEG;
    let (low, high) = (
        halves(horizon.pitch - shown).max(-36) - 1,
        halves(horizon.pitch + shown).min(36) + 1,
    );
    for step in low..=high {
        let deg = step as f32 * 2.5;
        if step == 0 || (deg - horizon.pitch).abs() > shown {
            continue;
        }
        let half_deg = match step.rem_euclid(4) {
            0 => 38.0,
            2 => 20.0,
            _ => 11.0,
        } / PX_PER_DEG;
        let (a, b) = (horizon.place(-half_deg, deg), horizon.place(half_deg, deg));
        ui.canvas.edged_line(a, b, 2.0, Theme::WHITE);
        if step.rem_euclid(2) != 0 {
            continue;
        }
        let label = format!("{:.0}", deg.abs());
        let style = flight(11.0, Theme::WHITE).of(GroupId::Attitude);
        for side in [-1.0_f32, 1.0] {
            let place = horizon.place(side * (half_deg + 14.0 / PX_PER_DEG), deg);
            ui.canvas.placed(place, level(horizon, 0.0), |c| {
                c.text(pt(0.0, 0.0), style, &label);
            });
        }
    }
    unusual(ui, horizon);
}

/// Chevrons that point back to the horizon at steep pitches.
fn unusual(ui: &mut Ui<'_, '_, Act>, horizon: &Horizon) {
    let toward: f32 = if horizon.pitch > 30.0 {
        1.0
    } else if horizon.pitch < -20.0 {
        -1.0
    } else {
        return;
    };
    for step in 1..=3_u8 {
        let deg = toward * (20.0 + 15.0 * f32::from(step));
        if (deg - horizon.pitch).abs() * PX_PER_DEG > LADDER_REACH {
            continue;
        }
        let tip = horizon.place(0.0, deg - toward * 1.8);
        for side in [-2.4_f32, 2.4] {
            let wing = horizon.place(side, deg + toward * 1.8);
            ui.canvas.line(tip, wing, 7.0, Theme::RED);
        }
    }
}

fn roll_scale(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, horizon: &Horizon) {
    let pfd = &scene.suite.settings.pfd;
    let centre = horizon.centre;
    // The scale turns with the sky, or stays while its pointer does.
    let scale_deg = if pfd.sky_pointer { 0.0 } else { -horizon.roll };
    let at = |deg: f32, radius: f32| polar(centre, radius, (scale_deg + deg).to_radians());
    let canvas = &mut *ui.canvas;
    canvas.arc(
        centre,
        ROLL_RADIUS,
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
            canvas.line(
                at(deg, ROLL_RADIUS),
                at(deg, ROLL_RADIUS + long),
                2.0,
                Theme::WHITE,
            );
        }
    }
    let triangle = |deg: f32, tip: f32, base: f32, half: f32, turn: f32| {
        let angle = (turn + deg).to_radians();
        let foot = polar(centre, base, angle);
        let side = |s: f32| polar(foot, half, angle + s * std::f32::consts::FRAC_PI_2);
        [polar(centre, tip, angle), side(1.0), side(-1.0)]
    };
    let zero = triangle(0.0, ROLL_RADIUS + 1.0, ROLL_RADIUS + 16.0, 8.0, scale_deg);
    canvas.polygon(&zero, Theme::WHITE);
    let pointer_deg = if pfd.sky_pointer { -horizon.roll } else { 0.0 };
    let pointer = triangle(0.0, ROLL_RADIUS - 1.0, ROLL_RADIUS - 16.0, 8.0, pointer_deg);
    canvas.polygon(&pointer, Theme::WHITE);
    if let (true, Some(tas)) = (pfd.standard_rate, scene.suite.flight.tas_kt) {
        // Bank of a three-degree-a-second turn at this speed.
        let bank = (tas.max(40.0) * 0.002_746).atan().to_degrees() as f32;
        for deg in [-bank, bank] {
            let mark = triangle(deg, ROLL_RADIUS + 1.0, ROLL_RADIUS + 12.0, 6.0, scale_deg);
            canvas.polygon(&mark, Theme::GREEN);
        }
    }
    if scene.suite.afcs.protection.armed && scene.suite.afcs.protection.enabled {
        protection_marks(ui, scene, &at);
    }
}

/// Double bars where envelope protection starts pushing, and lets go once it does.
fn protection_marks(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, at: &impl Fn(f32, f32) -> Point) {
    let afcs = &scene.suite.afcs;
    let [on, off] = scene.suite.aircraft.autopilot.protected_bank_deg;
    let pushing = afcs.protection.push().roll.map(|push| push.toward_deg);
    for side in [-1.0_f64, 1.0] {
        let pushed = pushing.is_some_and(|deg| deg * side > 0.0);
        let bank = (if pushed { off } else { on } * side) as f32;
        for apart in [-1.6_f32, 1.6] {
            ui.canvas.line(
                at(bank + apart, ROLL_RADIUS - 11.0),
                at(bank + apart, ROLL_RADIUS + 18.0),
                3.0,
                Theme::GREEN,
            );
        }
    }
}

/// What is outside: the flight path, the airport's traffic and the gates of the plan.
fn outside(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, horizon: &Horizon) {
    let suite = scene.suite;
    let pfd = &suite.settings.pfd;
    let Some(fix) = suite.sensed.gps else { return };
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let Some(heading) = heading else { return };
    let heading_true = heading + suite.flight.variation_deg;
    ui.canvas.layer(LayerId::Guidance);
    if pfd.pathways {
        pathways::draw(ui, suite, scene.at.area, horizon);
    }
    if pfd.traffic {
        for track in &suite.hazards.traffic {
            let Some(above) = track.above_ft.filter(|_| track.threat > Threat::Other) else {
                continue;
            };
            let right = wrap_180(track.bearing_deg - heading_true);
            if right.abs() > 38.0 {
                continue;
            }
            let along = track.distance_nm.max(0.05) * sim3x_avionics::earth::FEET_PER_NM;
            let place = horizon.place(right as f32, (above / along).atan().to_degrees() as f32);
            let near = (10.0 / track.distance_nm.max(0.5)).clamp(4.0, 12.0) as f32;
            if track.threat == Threat::Alert {
                ui.canvas.disc(place, near, Theme::YELLOW);
            } else {
                diamond(ui, place, near);
            }
        }
    }
    if pfd.flight_path_marker && fix.ground_speed_kt > 30.0 {
        let along_fpm = fix.ground_speed_kt * sim3x_avionics::earth::FEET_PER_NM / 60.0;
        let up = (fix.vertical_fpm / along_fpm).atan().to_degrees();
        let right = wrap_180(fix.track_deg - heading_true).clamp(-14.0, 14.0);
        marker(ui, horizon.place(right as f32, up as f32));
    }
}

fn diamond(ui: &mut Ui<'_, '_, Act>, at: Point, half: f32) {
    let corners = [
        pt(at.x, at.y - half),
        pt(at.x + half, at.y),
        pt(at.x, at.y + half),
        pt(at.x - half, at.y),
    ];
    ui.canvas.polygon(&corners, Theme::WHITE);
}

/// The flight path marker: a ring with wings and a fin.
fn marker(ui: &mut Ui<'_, '_, Act>, at: Point) {
    let canvas = &mut *ui.canvas;
    let strokes = [
        (pt(at.x - 21.0, at.y), pt(at.x - 9.0, at.y)),
        (pt(at.x + 9.0, at.y), pt(at.x + 21.0, at.y)),
        (pt(at.x, at.y - 18.0), pt(at.x, at.y - 9.0)),
    ];
    canvas.ring(at, 9.0, 5.0, Theme::with_alpha(Theme::BLACK, 170));
    canvas.ring(at, 9.0, 2.5, Theme::GREEN);
    for (a, b) in strokes {
        canvas.edged_line(a, b, 2.5, Theme::GREEN);
    }
}

/// The aircraft: two wedges below the centre and a bar at each side.
fn symbol(ui: &mut Ui<'_, '_, Act>, at: Point) {
    let canvas = &mut *ui.canvas;
    for side in [-1.0_f32, 1.0] {
        let x = |dx: f32| at.x + side * dx;
        let upper = [at, pt(x(86.0), at.y + 27.0), pt(x(67.0), at.y + 27.0)];
        let lower = [at, pt(x(67.0), at.y + 27.0), pt(x(48.0), at.y + 27.0)];
        canvas.edged_polygon(&upper, Theme::YELLOW, 1.0, Theme::BLACK);
        canvas.edged_polygon(
            &lower,
            sim_glass::Rgba8::rgb(196, 170, 0),
            1.0,
            Theme::BLACK,
        );
        let bar = [
            pt(x(112.0), at.y),
            pt(x(117.0), at.y - 4.5),
            pt(x(139.0), at.y - 4.5),
            pt(x(139.0), at.y + 4.5),
            pt(x(117.0), at.y + 4.5),
        ];
        canvas.edged_polygon(&bar, Theme::YELLOW, 1.0, Theme::BLACK);
    }
}
