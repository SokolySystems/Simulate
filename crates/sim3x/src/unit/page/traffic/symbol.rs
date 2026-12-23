//! The symbols of other aircraft and of vehicles.

use sim_glass::{Canvas, Point, Rect, Rgba8, Text, Theme, polar, pt};

use sim3x_avionics::suite::hazards::{Threat, TrafficTrack};

use super::super::super::style::{bold, narrow};
use super::super::super::symbols::Ground;
use super::super::chart_frame::dashed;

/// What stands on the ground.
const GROUND: Rgba8 = Rgba8::rgb(190, 108, 40);
/// The vectors of how traffic moves seen from the aircraft.
pub(super) const RELATIVE: Rgba8 = Rgba8::rgb(64, 214, 92);
/// The half of a symbol off the scale that is not lit.
const UNLIT: Rgba8 = Rgba8::rgb(72, 76, 82);
/// Rate from which on a climb or descent is told, feet per minute.
const TREND_FPM: f64 = 500.0;

/// The line that says where traffic goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Vector {
    /// Along its track over the ground.
    Absolute,
    /// To where it will stand seen from the aircraft.
    Relative(Point),
}

/// How one aircraft is shown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark<'a> {
    pub(crate) track: &'a TrafficTrack,
    /// Half the size of the symbol, pixels.
    pub(crate) size: f32,
    /// Where its track points on the screen, when it tells it.
    pub(crate) turned_rad: Option<f32>,
    pub(crate) vector: Option<Vector>,
    /// Its relative altitude and trend are written beside it.
    pub(crate) label: bool,
    /// Its name is written beneath it.
    pub(crate) ident: bool,
    /// The pilot has picked it out.
    pub(crate) chosen: bool,
    /// What it is drawn on.
    pub(crate) ground: Ground,
    /// It is farther away than what is shown: this is only its direction.
    pub(crate) off_scale: bool,
}

/// Draws an aircraft at `at`.
pub(crate) fn draw(c: &mut Canvas<'_>, at: Point, mark: &Mark<'_>) {
    let threat = mark.track.threat;
    let colour = match threat {
        Threat::Alert => Theme::YELLOW,
        Threat::Ground => GROUND,
        _ => mark.ground.ink(),
    };
    vector(c, at, mark, colour);
    if mark.chosen {
        c.disc(at, mark.size * 1.75, Theme::BLACK);
        c.disc(at, mark.size * 1.6, Theme::WHITE);
        let body = body(at, mark.size, mark.turned_rad);
        let inside = match threat {
            Threat::Alert => Theme::YELLOW,
            Threat::Ground => GROUND,
            _ => Rgba8::rgb(24, 26, 30),
        };
        c.edged_polygon(&body, inside, 1.2, Theme::BLACK);
    } else if threat == Threat::Alert {
        alert(c, at, mark);
    } else if mark.track.traffic.vehicle {
        vehicle(c, at, mark, colour);
    } else {
        let body = body(at, mark.size, mark.turned_rad);
        if threat == Threat::Near {
            c.edged_polygon(&body, colour, 1.0, Theme::BLACK);
        } else {
            // Dark on white ground, it needs no edge to stand out.
            if mark.ground == Ground::Coloured {
                c.outline(&body, 4.0, Theme::BLACK);
            }
            c.outline(&body, 2.0, colour);
        }
    }
    words(c, at, mark, colour);
}

/// An arrowhead along the track, or a diamond when the track is not known.
fn body(at: Point, size: f32, turned_rad: Option<f32>) -> [Point; 4] {
    let Some(turned) = turned_rad else {
        return [
            pt(at.x, at.y - size),
            pt(at.x + size, at.y),
            pt(at.x, at.y + size),
            pt(at.x - size, at.y),
        ];
    };
    [
        (1.25, 0.0),
        (1.2, 2.5),
        (0.35, std::f32::consts::PI),
        (1.2, -2.5),
    ]
    .map(|(far, angle)| polar(at, size * far, turned + angle))
}

/// A yellow disc, with the arrowhead in it. Off the scale only its lower half is lit.
fn alert(c: &mut Canvas<'_>, at: Point, mark: &Mark<'_>) {
    let half = if mark.turned_rad.is_some() {
        mark.size * 1.4
    } else {
        mark.size
    };
    c.disc(at, half * 1.15, Theme::BLACK);
    if mark.off_scale {
        c.disc(at, half, UNLIT);
        let lit: Vec<Point> = (0..=16_u8)
            .map(|step| {
                let angle =
                    std::f32::consts::FRAC_PI_3 + f32::from(step) / 16.0 * std::f32::consts::PI;
                polar(at, half, angle)
            })
            .collect();
        c.polygon(&lit, Theme::YELLOW);
    } else {
        c.disc(at, half, Theme::YELLOW);
    }
    if let Some(turned) = mark.turned_rad {
        let body = body(at, mark.size * 0.85, Some(turned));
        c.edged_polygon(&body, Theme::YELLOW, 1.6, Theme::BLACK);
    }
}

/// A box on wheels, pointed toward where it goes when that is known.
fn vehicle(c: &mut Canvas<'_>, at: Point, mark: &Mark<'_>, colour: Rgba8) {
    let s = mark.size;
    let nose = if mark.turned_rad.is_some() { 1.25 } else { 0.8 };
    c.placed(at, mark.turned_rad.unwrap_or(0.0), |c| {
        for (x, y) in [(-0.95, -0.4), (0.95, -0.4), (-0.95, 0.6), (0.95, 0.6)] {
            let wheel = Rect::centred(pt(x * s, y * s), s * 0.4, s * 0.5);
            c.fill(wheel, colour);
        }
        let shell = [
            pt(-0.7 * s, 0.9 * s),
            pt(-0.7 * s, -0.7 * s),
            pt(0.0, -nose * s),
            pt(0.7 * s, -0.7 * s),
            pt(0.7 * s, 0.9 * s),
        ];
        c.edged_polygon(&shell, Theme::BLACK, 1.8, colour);
    });
}

fn vector(c: &mut Canvas<'_>, at: Point, mark: &Mark<'_>, colour: Rgba8) {
    match (mark.vector, mark.turned_rad) {
        (Some(Vector::Absolute), Some(turned)) => {
            let from = polar(at, mark.size * 1.6, turned);
            let to = polar(at, mark.size * 3.6, turned);
            c.edged_line(from, to, 1.8, colour);
        }
        (Some(Vector::Relative(to)), _) => {
            c.line(at, to, 4.0, Theme::SHADE);
            dashed(c, &[at, to], 2.2, RELATIVE);
        }
        _ => {}
    }
}

/// Relative altitude in hundreds of feet, above the symbol of what is above; the trend
/// beside it; and the name beneath.
fn words(c: &mut Canvas<'_>, at: Point, mark: &Mark<'_>, colour: Rgba8) {
    let out = if mark.chosen || mark.track.threat == Threat::Alert {
        mark.size * 1.7
    } else {
        mark.size * 1.2
    };
    let below = at.y + out + 8.0;
    let mut name_y = below;
    let hundreds = mark.track.above_ft.map(|above| (above / 100.0).round());
    if let Some(hundreds) = hundreds.filter(|_| mark.label) {
        let y = if hundreds >= 0.0 {
            at.y - out - 8.0
        } else {
            below
        };
        if hundreds < 0.0 {
            name_y += 12.0;
        }
        let told = format!("{hundreds:+03.0}");
        letters(c, pt(at.x, y), bold(10.5, colour), &told, mark.ground);
    }
    if mark.label && mark.track.traffic.vs_fpm.abs() >= TREND_FPM {
        trend(
            c,
            pt(at.x + out + 7.0, at.y),
            mark.track.traffic.vs_fpm > 0.0,
            colour,
        );
    }
    if mark.ident {
        let style = narrow(9.5, colour);
        let name = &mark.track.traffic.ident;
        letters(c, pt(at.x, name_y), style, name, mark.ground);
    }
}

/// Yellow and brown are read on white ground only over a dark plate.
fn letters(c: &mut Canvas<'_>, at: Point, style: Text, text: &str, ground: Ground) {
    if ground == Ground::White && style.colour != ground.ink() {
        let wide = c.width(style, text) + 4.0;
        c.fill(Rect::centred(at, wide, style.size + 2.0), ground.plate());
    }
    c.text(at, style, text);
}

/// An arrow up or down.
fn trend(c: &mut Canvas<'_>, at: Point, climbs: bool, colour: Rgba8) {
    let up = if climbs { -1.0 } else { 1.0 };
    let tip = pt(at.x, at.y + up * 7.0);
    let head = [
        pt(at.x - 4.0, tip.y - up * 5.0),
        tip,
        pt(at.x + 4.0, tip.y - up * 5.0),
    ];
    c.line(pt(at.x, at.y - up * 7.0), tip, 2.0, colour);
    c.path(&head, 2.0, colour);
}
