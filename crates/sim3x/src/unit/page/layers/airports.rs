//! Airports drawn with their runways.

use sim_glass::{Canvas, MapProjection, Rect, Rgba8, Theme, polar};

use sim3x_avionics::earth::{FEET_PER_METRE, FEET_PER_NM};
use sim3x_avionics::navdata::{Airport, PointKind, Runway, Surface};

use super::super::super::View;
use super::super::super::detail::Shows;
use super::super::super::style::{bold, narrow};
use super::super::super::symbols::Ground;
use super::super::chart_frame::{dashed, scale_nm};

/// Length of an extended centre line, nautical miles.
const EXTENSION_NM: f64 = 12.5;
/// How far out along it a runway's number stands: so many scale bars, but no farther than
/// so many nautical miles.
const NUMBER_AT: [f64; 2] = [2.5, 10.0];

/// The runways of the airports near, to scale, where the map is close enough.
pub(crate) fn diagrams(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let shows = Shows::on(view, map);
    if !shows.pavement() {
        return;
    }
    for airport in &view.cache.around.airports {
        for runway in &airport.runways {
            pavement(c, runway, map);
            if shows.runway_numbers() {
                numbers(c, runway, map, shows.ground());
            }
        }
    }
}

/// One airport's runways with their numbers.
pub(crate) fn diagram(c: &mut Canvas<'_>, airport: &Airport, map: &MapProjection) {
    for runway in &airport.runways {
        pavement(c, runway, map);
        numbers(c, runway, map, Ground::Coloured);
    }
}

fn pavement(c: &mut Canvas<'_>, runway: &Runway, map: &MapProjection) {
    let feet_per_px = map.metres_per_pixel() * FEET_PER_METRE;
    let ends = runway.ends.each_ref();
    let [from, to] = ends.map(|end| map.project(end.threshold.lat_deg, end.threshold.lon_deg));
    let width = (runway.width_ft / feet_per_px).clamp(3.0, 40.0) as f32;
    let surface = if Surface::named(&runway.surface) == Surface::Soft {
        Rgba8::rgb(106, 142, 84)
    } else {
        Rgba8::rgb(196, 200, 204)
    };
    c.line(from, to, width + 2.0, Theme::BLACK);
    c.line(from, to, width, surface);
}

/// The numbers beyond the ends of a runway long enough on the screen to tell them apart.
fn numbers(c: &mut Canvas<'_>, runway: &Runway, map: &MapProjection, ground: Ground) {
    let ends = runway.ends.each_ref();
    let places = ends.map(|end| map.project(end.threshold.lat_deg, end.threshold.lon_deg));
    let [from, to] = places;
    if (from.x - to.x).hypot(from.y - to.y) < 40.0 {
        return;
    }
    for (end, place) in ends.into_iter().zip(places) {
        let at = polar(place, 13.0, map.screen_angle(end.course_deg + 180.0));
        c.disc(at, 10.0, ground.shade());
        c.text(at, narrow(10.0, ground.ink()), &end.ident);
    }
}

/// The airport the flight leads to, or the nearest.
fn led_to<'a>(view: &View<'a>) -> Option<&'a str> {
    let planned = view.suite.fms.plan.points.iter().map(|p| &p.point);
    let direct = view.suite.fms.leg.iter().map(|leg| &leg.to.point);
    let mut airports = planned
        .chain(direct)
        .filter(|point| point.kind == PointKind::Airport);
    let nearest = view.suite.nearest_airport.as_ref();
    let point = airports.next_back().or(nearest)?;
    Some(&point.ident)
}

/// The extended centre lines of the runways of the airport the flight leads to, each with
/// its number.
pub(crate) fn extensions(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    const GREEN: Rgba8 = Rgba8::rgb(108, 204, 92);
    const DARK_GREEN: Rgba8 = Rgba8::rgb(28, 58, 28);
    let shows = Shows::on(view, map);
    let airports = &view.cache.around.airports;
    let airport = led_to(view).and_then(|ident| airports.iter().find(|a| a.point.ident == ident));
    let Some(airport) = airport.filter(|_| shows.runway_extensions()) else {
        return;
    };
    let ends = || airport.runways.iter().flat_map(|runway| &runway.ends);
    let out = |end: &sim3x_avionics::navdata::RunwayEnd, nm: f64| {
        let at = end.threshold.moved(end.course_deg + 180.0, nm);
        map.project(at.lat_deg, at.lon_deg)
    };
    for end in ends() {
        let line = [out(end, 0.0), out(end, EXTENSION_NM)];
        c.path(&line, 4.6, DARK_GREEN);
        dashed(c, &line, 2.4, GREEN);
    }
    if !shows.runway_numbers() {
        return;
    }
    let [bars, most_nm] = NUMBER_AT;
    let nm = (scale_nm(map) * bars).min(most_nm);
    for end in ends() {
        let style = bold(10.5, Theme::BLACK);
        let plate = Rect::centred(out(end, nm), c.width(style, &end.ident) + 7.0, 16.0);
        c.fill(plate, Theme::WHITE);
        c.frame(plate, 1.0, Theme::BLACK);
        c.text(plate.centre(), style, &end.ident);
    }
}

/// Miles a runway of `feet` spans.
pub(crate) fn miles(feet: f64) -> f64 {
    feet / FEET_PER_NM
}
