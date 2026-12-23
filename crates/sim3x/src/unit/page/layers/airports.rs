//! Airports drawn with their runways.

use sim_glass::{Canvas, MapProjection, Rgba8, Theme, pt};

use sim3x_avionics::earth::FEET_PER_NM;
use sim3x_avionics::navdata::{Airport, PointKind};

use super::super::super::View;
use super::super::super::style::narrow;
use super::super::chart_frame::dashed;

/// Length of an extended centre line, nautical miles.
const EXTENSION_NM: f64 = 5.0;

/// The runways of the airports near, to scale.
pub(crate) fn diagrams(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    for airport in &view.cache.around.airports {
        diagram(c, airport, map);
    }
}

/// One airport's runways with their numbers.
pub(crate) fn diagram(c: &mut Canvas<'_>, airport: &Airport, map: &MapProjection) {
    let feet_per_px = map.metres_per_pixel() * sim3x_avionics::earth::FEET_PER_METRE;
    for runway in &airport.runways {
        let [a, b] = &runway.ends;
        let ends = [a, b].map(|end| map.project(end.threshold.lat_deg, end.threshold.lon_deg));
        let [from, to] = ends;
        let width = (runway.width_ft / feet_per_px).clamp(3.0, 40.0) as f32;
        let hard = !matches!(
            runway.surface.as_str(),
            "Turf" | "Dirt" | "Gravel" | "Water"
        );
        let surface = if hard {
            Rgba8::rgb(196, 200, 204)
        } else {
            Rgba8::rgb(106, 142, 84)
        };
        c.line(from, to, width + 2.0, Theme::BLACK);
        c.line(from, to, width, surface);
        let long = (from.x - to.x).hypot(from.y - to.y);
        if long < 40.0 {
            continue;
        }
        for (end, place) in [a, b].into_iter().zip(ends) {
            let turned = map.screen_angle(end.course_deg + 180.0);
            let at = sim_glass::polar(place, 13.0, turned);
            c.disc(at, 10.0, Theme::DARK_SHADE);
            c.text(at, narrow(10.0, Theme::WHITE), &end.ident);
        }
    }
}

/// The extended centre lines of the plan's first and last airports, or of the nearest.
pub(crate) fn extensions(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let points = &view.suite.fms.plan.points;
    let destination = points
        .iter()
        .rev()
        .find(|p| p.point.kind == PointKind::Airport)
        .map(|p| p.point.ident.as_str());
    let nearest = view
        .suite
        .nearest_airport
        .as_ref()
        .map(|p| p.ident.as_str());
    let Some(ident) = destination.or(nearest) else {
        return;
    };
    let airports = &view.cache.airports;
    let Some(airport) = airports.iter().find(|a| a.point.ident == ident) else {
        return;
    };
    for end in airport.runways.iter().flat_map(|runway| &runway.ends) {
        let far = end.threshold.moved(end.course_deg + 180.0, EXTENSION_NM);
        let ends = [end.threshold, far].map(|at| map.project(at.lat_deg, at.lon_deg));
        dashed(c, &ends, 1.8, Theme::WHITE);
        for mile in 1..=(EXTENSION_NM as u8) {
            let at = end.threshold.moved(end.course_deg + 180.0, f64::from(mile));
            let place = map.project(at.lat_deg, at.lon_deg);
            let across = map.screen_angle(end.course_deg + 90.0);
            let half = 5.0;
            c.line(
                sim_glass::polar(place, half, across),
                sim_glass::polar(place, -half, across),
                1.8,
                Theme::WHITE,
            );
        }
        let [_, far] = ends;
        if map.rect.contains(far) {
            let at = pt(far.x, far.y);
            super::label(c, at, 9.5, Theme::WHITE, &end.ident);
        }
    }
}

/// Miles a runway of `feet` spans.
pub(crate) fn miles(feet: f64) -> f64 {
    feet / FEET_PER_NM
}
