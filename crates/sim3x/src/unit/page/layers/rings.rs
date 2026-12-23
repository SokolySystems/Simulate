//! Rings and lines that show where the aircraft can get to.

use sim_glass::{Canvas, MapProjection, Point, Theme, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;

use super::super::chart_frame::dashed;
use super::traced;

/// Points of a ring.
const RING_POINTS: u8 = 48;

/// Where the aircraft can fly to in `hours` at its present airspeed, moved by the wind.
fn reach(suite: &Suite, at: LatLon, hours: f64) -> Option<Vec<LatLon>> {
    let tas = suite.flight.tas_kt.filter(|tas| *tas > 40.0)?;
    let centre = suite.flight.wind.map_or(at, |wind| {
        at.moved(wind.from_deg() + 180.0, wind.speed_kt() * hours)
    });
    let ring = (0..=RING_POINTS).map(|step| {
        centre.moved(
            f64::from(step) * 360.0 / f64::from(RING_POINTS),
            tas * hours,
        )
    });
    Some(ring.collect())
}

/// Draws the rings and lines the map is set up to show.
pub(crate) fn rings(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let Some(fix) = suite.sensed.gps else { return };
    let setup = &suite.settings.map;
    if let Some(reserve) = setup.fuel_reserve_min {
        fuel(c, suite, map, f64::from(reserve) / 60.0);
    }
    if setup.glide_ring && !suite.glide.ring.is_empty() && !suite.sensed.on_ground {
        let mut ring = suite.glide.ring.clone();
        ring.extend(ring.first().copied());
        c.path(&traced(map, &ring), 2.0, Theme::CYAN);
    }
    let here = map.project(fix.at.lat_deg, fix.at.lon_deg);
    if let Some(best) = suite
        .glide
        .best
        .as_ref()
        .filter(|_| setup.best_airport_line)
    {
        let to = map.project(best.at.lat_deg, best.at.lon_deg);
        chevrons(c, here, to);
    }
    if setup.altitude_arc {
        altitude_arc(c, suite, map);
    }
}

fn fuel(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection, reserve_h: f64) {
    let endurance = suite.engine.endurance_h(&suite.sensed.engine);
    let (Some(fix), Some(endurance)) = (suite.sensed.gps, endurance) else {
        return;
    };
    let short = endurance < reserve_h;
    let colour = if short { Theme::YELLOW } else { Theme::GREEN };
    if let Some(ring) = reach(suite, fix.at, endurance) {
        c.path(&traced(map, &ring), 2.0, colour);
    }
    if !short && let Some(ring) = reach(suite, fix.at, endurance - reserve_h) {
        dashed(c, &traced(map, &ring), 2.0, colour);
    }
}

fn chevrons(c: &mut Canvas<'_>, from: Point, to: Point) {
    const APART: f32 = 18.0;
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    let angle = dx.atan2(-dy);
    let count = ((length / APART) as usize).min(120);
    for step in 1..count {
        let along = step as f32 * APART;
        let tip = polar(from, along + 5.0, angle);
        let arm = |side: f32| {
            let back = polar(from, along - 3.0, angle);
            polar(back, 6.0 * side, angle + std::f32::consts::FRAC_PI_2)
        };
        c.path(&[arm(-1.0), tip, arm(1.0)], 2.2, Theme::CYAN);
    }
}

/// The arc along the track on which the selected altitude is reached.
fn altitude_arc(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let (Some(fix), Some(altitude), Some(air)) =
        (suite.sensed.gps, suite.flight.altitude_ft, suite.sensed.air)
    else {
        return;
    };
    let to_go = suite.selections.altitude_ft - altitude;
    if air.vs_fpm.abs() < 100.0 || to_go.abs() < 100.0 || (to_go > 0.0) != (air.vs_fpm > 0.0) {
        return;
    }
    let nm = to_go / air.vs_fpm / 60.0 * fix.ground_speed_kt;
    let points: Vec<LatLon> = (-10..=10_i8)
        .map(|step| fix.at.moved(fix.track_deg + f64::from(step) * 1.5, nm))
        .collect();
    let points: Vec<Point> = points
        .iter()
        .map(|at| map.project(at.lat_deg, at.lon_deg))
        .collect();
    if let Some(middle) = points.get(10)
        && map.rect.contains(pt(middle.x, middle.y))
    {
        c.path(&points, 3.0, Theme::CYAN);
    }
}
