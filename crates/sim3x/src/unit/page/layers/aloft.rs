//! Winds and temperatures aloft.

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, polar, pt};

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::sensed::{Aloft, AloftStation};

use super::super::super::style::bold;

const GREEN: Rgba8 = Rgba8::rgb(40, 226, 40);
/// Length of a barb's staff, pixels.
const STAFF: f32 = 30.0;
/// Barbs of stations nearer together than this would run into each other, pixels.
const CROWDED_PX: f32 = 62.0;
/// Weaker winds have no direction to speak of, knots.
const CALM_KT: f64 = 5.0;

fn at_level(station: &AloftStation, altitude_ft: f64) -> Option<(LatLon, &Aloft)> {
    let levels = station.levels.iter();
    let mut wanted = levels.filter(|level| level.altitude_ft == altitude_ft);
    wanted.next().map(|level| (station.at, level))
}

/// A wind barb: a dot where the wind blows and a staff to where it comes from, with a short
/// flag for five knots, a long one for ten and a triangle for fifty.
pub(crate) fn barb(c: &mut Canvas<'_>, at: Point, from_rad: f32, speed_kt: f64) {
    const GAP: f32 = 5.0;
    c.disc(at, 3.6, GREEN);
    if speed_kt < CALM_KT {
        return;
    }
    let fives = (speed_kt / 5.0).round() as u32;
    let (fifties, tens, five) = (fives / 10, fives % 10 / 2, fives % 2);
    c.placed(at, from_rad, |c| {
        c.line(pt(0.0, 0.0), pt(0.0, -STAFF), 1.8, GREEN);
        let mut along = -STAFF;
        for _ in 0..fifties {
            let flag = [pt(0.0, along), pt(11.0, along), pt(0.0, along + GAP + 1.0)];
            c.polygon(&flag, GREEN);
            along += GAP + 2.5;
        }
        let long = (0..tens).map(|_| 11.0);
        for flag in long.chain((0..five).map(|_| 6.0)) {
            c.line(pt(0.0, along), pt(flag, along - flag * 0.3), 1.8, GREEN);
            along += GAP;
        }
    });
}

/// The winds of `stations` at an altitude: barbs, or lines that follow the wind where there
/// is no room for barbs.
pub(crate) fn winds(
    c: &mut Canvas<'_>,
    map: &MapProjection,
    stations: &[AloftStation],
    altitude_ft: f64,
) {
    let known: Vec<(Point, f32, f64)> = stations
        .iter()
        .filter_map(|station| at_level(station, altitude_ft))
        .map(|(at, wind)| {
            let place = map.project(at.lat_deg, at.lon_deg);
            (place, map.screen_angle(wind.from_deg), wind.speed_kt)
        })
        .collect();
    let nearest = known.first().map(|(first, ..)| {
        let others = known.iter().skip(1);
        others
            .map(|(at, ..)| (at.x - first.x).hypot(at.y - first.y))
            .fold(f32::INFINITY, f32::min)
    });
    if nearest.is_some_and(|px| px < CROWDED_PX) {
        lines(c, map.rect, &known);
        return;
    }
    let shown = map.rect.inset(-STAFF);
    for (at, from, speed_kt) in known {
        if shown.contains(at) {
            barb(c, at, from, speed_kt);
        }
    }
}

/// The way the wind blows at `at`, as a step of one pixel, from the stations about it.
fn flow(known: &[(Point, f32, f64)], at: Point, reach: f32) -> Option<[f32; 2]> {
    let mut near = f32::INFINITY;
    let sum = known.iter().fold([0.0_f32; 2], |sum, (place, from, _)| {
        let square = (place.x - at.x).powi(2) + (place.y - at.y).powi(2);
        near = near.min(square);
        let weight = 1.0 / (square + 30.0).powi(2);
        // It blows away from where it comes from.
        let [x, y] = sum;
        [x - from.sin() * weight, y + from.cos() * weight]
    });
    let [x, y] = sum;
    let length = x.hypot(y);
    (near.sqrt() < reach && length > 0.0).then(|| [x / length, y / length])
}

/// Lines along the wind, with arrows. They say nothing of its strength.
fn lines(c: &mut Canvas<'_>, rect: Rect, known: &[(Point, f32, f64)]) {
    const APART: f32 = 44.0;
    const STEP: f32 = 8.0;
    const STEPS: usize = 13;
    let columns = (rect.w / APART).ceil() as u16;
    let rows = (rect.h / APART).ceil() as u16;
    for index in 0..columns * rows {
        let (row, column) = (f32::from(index / columns), f32::from(index % columns));
        // Every other row is moved by half, so that the lines do not end side by side.
        let shift = if row % 2.0 > 0.5 { 0.5 } else { 0.0 };
        let mut at = pt(
            rect.x + (column + shift) * APART,
            rect.y + (row + 0.5) * APART,
        );
        let mut line = vec![at];
        for _ in 0..STEPS {
            let Some([x, y]) = flow(known, at, CROWDED_PX) else {
                break;
            };
            at = pt(at.x + x * STEP, at.y + y * STEP);
            line.push(at);
        }
        c.path(&line, 1.4, GREEN);
        let middle = line.len() / 2;
        if let (Some(before), Some(tip)) = (line.get(middle.wrapping_sub(1)), line.get(middle)) {
            let angle = (tip.x - before.x).atan2(before.y - tip.y);
            let back = |side: f32| polar(*tip, 7.0, angle + side);
            c.polygon(&[polar(*tip, 2.0, angle), back(2.6), back(-2.6)], GREEN);
        }
    }
}

/// The temperatures of `stations` at an altitude, as the settings write them.
pub(crate) fn temperatures(
    c: &mut Canvas<'_>,
    map: &MapProjection,
    stations: &[AloftStation],
    altitude_ft: f64,
    written: impl Fn(f64) -> String,
) {
    let mut taken: Vec<Point> = Vec::new();
    for (at, level) in stations.iter().filter_map(|s| at_level(s, altitude_ft)) {
        let at = map.project(at.lat_deg, at.lon_deg);
        let crowded = taken
            .iter()
            .any(|other| (other.x - at.x).abs() < 46.0 && (other.y - at.y).abs() < 20.0);
        if crowded || !map.rect.inset(8.0).contains(at) {
            continue;
        }
        taken.push(at);
        let style = bold(12.0, Theme::CYAN);
        let text = written(level.temperature_c);
        let plate = Rect::centred(at, c.width(style, &text) + 6.0, 17.0);
        c.fill(plate, Theme::DARK_SHADE);
        c.text(at, style, &text);
    }
}
