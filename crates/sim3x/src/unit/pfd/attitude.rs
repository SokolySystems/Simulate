//! The attitude indicator.

use sim_glass::{GroupId, LayerId, Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::sensed::Attitude;

use super::super::act::{Act, Popup};
use super::super::style::flight;
use super::eye::Eye;
use super::{FAILED, PX_PER_DEG, Scene, chevrons, director, incidence, outside, roll};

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
    /// The horizon of `attitude` round the aircraft symbol at `centre`.
    fn of(centre: Point, attitude: &Attitude) -> Self {
        Self {
            centre,
            pitch: attitude.pitch_deg as f32,
            roll: attitude.roll_deg as f32,
        }
    }

    /// The direction that appears at `at`: degrees right of the nose and above the
    /// horizon.
    fn direction(&self, at: Point) -> [f32; 2] {
        let (x, y) = (at.x - self.centre.x, at.y - self.centre.y);
        let (sin, cos) = self.roll.to_radians().sin_cos();
        let (right, down) = (x * cos - y * sin, x * sin + y * cos);
        [right / PX_PER_DEG, self.pitch - down / PX_PER_DEG]
    }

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

/// What lies behind the instruments: the sky, the ground and what is on it. Where the
/// host draws the terrain, that shows through.
pub(super) fn behind(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: Option<&Eye>) {
    let at = &scene.at;
    let round = scene.suite.settings.pfd.round_attitude && at.wide;
    ui.canvas.layer(LayerId::Background);
    let Some(attitude) = scene.suite.sensed.attitude else {
        ui.canvas.fill(at.area, Theme::BLACK);
        return;
    };
    let horizon = Horizon::of(at.centre, &attitude);
    if round {
        ui.canvas.fill(at.area, Theme::BLACK);
        ball(ui, &horizon);
        return;
    }
    if !scene.terrain_drawn {
        sky_and_ground(ui, at.area, &horizon);
    }
    edge_band(ui, scene, &horizon, eye);
    ui.canvas.layer(LayerId::Attitude);
    let flat = horizon.place(0.0, 0.0);
    // The terrain is drawn as an eye sees it, which the line must agree with.
    let seen = eye.filter(|_| scene.terrain_drawn);
    let flat = seen.map_or(Some(flat), |eye| eye.sight(0.0, 0.0));
    if let Some(flat) = flat {
        let far = at.area.w;
        let end = |deg: f32| polar(flat, far, level(&horizon, deg));
        ui.canvas.line(end(-90.0), end(90.0), 2.0, Theme::WHITE);
    }
    if let Some(eye) = eye {
        outside::draw(ui, scene, eye);
    }
}

/// The attitude indicator, or the words and the cross that say there is none.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, eye: Option<&Eye>) {
    let at = &scene.at;
    // Beneath everything else there is to touch.
    ui.hit(at.between_tapes(), Act::Open(Popup::PfdOptions));
    let Some(attitude) = scene.suite.sensed.attitude else {
        without(ui, scene);
        return;
    };
    let horizon = Horizon::of(at.centre, &attitude);
    ui.canvas.layer(LayerId::Attitude);
    chevrons::draw(ui, scene, &horizon);
    ladder(ui, &horizon);
    ui.canvas.layer(LayerId::Guidance);
    roll::draw(ui, scene, horizon.roll);
    let usual = !super::unusual(scene.suite);
    if usual {
        director::draw(ui, scene, &horizon);
    }
    incidence::draw(ui, scene);
    symbol(ui, at.centre);
    if let Some(eye) = eye.filter(|_| usual) {
        outside::flight_path(ui, scene, eye);
    }
    aligning(ui, scene);
}

/// No attitude: the roll scale and the aircraft symbol stay, over the words that say why.
fn without(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let at = &scene.at;
    let between = at.between_tapes();
    let level_sought = scene.suite.sensed.aligning.is_some();
    if !level_sought {
        ui.canvas.layer(LayerId::Background);
        ui.canvas.fill(between, FAILED);
    }
    ui.canvas.layer(LayerId::Guidance);
    roll::draw(ui, scene, 0.0);
    symbol(ui, at.centre);
    if level_sought {
        aligning(ui, scene);
        return;
    }
    ui.canvas.layer(LayerId::Failure);
    super::airspeed::cross(ui, between, 5.0);
    let word = pt(at.centre.x, at.centre.y - WORD_PX);
    ui.canvas
        .text(word, flight(16.0, Theme::YELLOW), "ATTITUDE FAIL");
}

/// How far above the aircraft symbol the state of the attitude reference stands, pixels.
const WORD_PX: f32 = 62.0;

/// That the attitude reference finds its level, how far it has got, and, while it gives no
/// attitude in flight, what helps it.
fn aligning(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let sensed = &scene.suite.sensed;
    let Some(done) = sensed.aligning else { return };
    let centre = scene.at.centre;
    let word = pt(centre.x, centre.y - WORD_PX);
    ui.canvas
        .text(word, flight(16.0, Theme::YELLOW), "AHRS ALIGN");
    let bar = Rect::centred(pt(centre.x, word.y + 23.0), 176.0, 15.0);
    let (share, _) = bar.split_left(bar.w * done.clamp(0.0, 1.0) as f32);
    let dim = Theme::mix(Theme::YELLOW, Theme::BLACK, 0.55);
    ui.canvas.fill(share, dim);
    ui.canvas.frame(bar, 1.5, Theme::YELLOW);
    if sensed.attitude.is_none() && !sensed.on_ground {
        let below = pt(centre.x, bar.bottom() + 14.0);
        let style = flight(12.0, Theme::YELLOW);
        ui.canvas.text(below, style, "KEEP WINGS LEVEL");
    }
}

/// How wide the band of the hidden half is, pixels: at the top it must show below the
/// mode annunciator.
const BAND_PX: [f32; 2] = [56.0, 26.0];

/// When the ground or the sky fills the view, a band of the other at the edge that is
/// nearer to it, so that neither is lost from sight.
fn edge_band(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>, horizon: &Horizon, eye: Option<&Eye>) {
    let area = scene.at.area;
    let corners = [
        pt(area.x, area.y),
        pt(area.right(), area.y),
        pt(area.right(), area.bottom()),
        pt(area.x, area.bottom()),
    ];
    let ups = corners.map(|corner| horizon.direction(corner)[1]);
    let highest = ups.into_iter().fold(f32::MIN, f32::max);
    let lowest = ups.into_iter().fold(f32::MAX, f32::min);
    let relief = eye.filter(|_| scene.terrain_drawn);
    let covered = |eye: &Eye| {
        let above = corners
            .iter()
            .filter(|corner| horizon.direction(**corner)[1] > 0.0);
        let mut above = above.map(|corner| horizon.direction(*corner));
        above.all(|[right, up]| eye.skyline_deg(right, &scene.cache.ahead) > f64::from(up))
    };
    // Across the view, as far in from its edge as seen from the aircraft symbol.
    let edge = |toward: f32| {
        let way = polar(pt(0.0, 0.0), 1.0, level(horizon, toward));
        let reach = |room: f32, step: f32| {
            if step.abs() < 1e-3 {
                f32::MAX
            } else {
                room / step.abs()
            }
        };
        let (centre, across) = (horizon.centre, area.w / 2.0);
        let room = if way.y < 0.0 {
            centre.y - area.y
        } else {
            area.bottom() - centre.y
        };
        reach(across, way.x).min(reach(room, way.y)) / PX_PER_DEG
    };
    let [below_modes, at_foot] = BAND_PX.map(|px| px / PX_PER_DEG);
    let (colour, from, to) = if highest < 0.0 || relief.is_some_and(covered) {
        let from = horizon.pitch + edge(0.0) - below_modes;
        (Theme::SKY_LOW, from, highest + 10.0)
    } else if lowest > 0.0 {
        let from = horizon.pitch - edge(180.0) + at_foot;
        (Theme::GROUND_FAR, from, lowest - 10.0)
    } else {
        return;
    };
    let band = [
        horizon.place(-180.0, from),
        horizon.place(180.0, from),
        horizon.place(180.0, to),
        horizon.place(-180.0, to),
    ];
    ui.canvas.clipped(area, |c| c.polygon(&band, colour));
}

/// The screen angle, radians clockwise from up, of the direction `deg` from the
/// aircraft's up when the wings are level with the earth.
fn level(horizon: &Horizon, deg: f32) -> f32 {
    (deg - horizon.roll).to_radians()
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
