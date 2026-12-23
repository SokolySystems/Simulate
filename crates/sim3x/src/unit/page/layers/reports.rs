//! The symbols of airport reports, pilots' reports and lightning.

use sim_glass::{Canvas, MapProjection, Point, Rgba8, Theme, pt};

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::sensed::{Intensity, Metar, PilotReport, Reported, SkyCover};

/// The colour of an airport's flight conditions.
pub(crate) fn conditions(metar: &Metar) -> Rgba8 {
    flight_conditions(metar.ceiling_ft, metar.visibility_sm)
}

/// The colour of the conditions under a ceiling, feet above the ground, at a visibility,
/// statute miles.
pub(crate) fn flight_conditions(ceiling_ft: Option<f64>, visibility_sm: Option<f64>) -> Rgba8 {
    let ceiling = ceiling_ft.unwrap_or(f64::INFINITY);
    let Some(visibility) = visibility_sm else {
        return Rgba8::rgb(150, 154, 158);
    };
    if ceiling < 500.0 || visibility < 1.0 {
        Theme::RED
    } else if ceiling < 1_000.0 || visibility < 3.0 {
        Theme::YELLOW
    } else if ceiling <= 3_000.0 || visibility <= 5.0 {
        Rgba8::rgb(70, 200, 60)
    } else {
        Rgba8::rgb(130, 226, 236)
    }
}

/// The flag of flight conditions: a triangle that hangs from a line. `at` is the line's
/// right end.
pub(crate) fn flag(c: &mut Canvas<'_>, at: Point, colour: Rgba8) {
    let left = at.x - 19.0;
    let hanging = [
        pt(left, at.y),
        pt(left + 11.0, at.y),
        pt(left + 5.5, at.y + 11.0),
    ];
    c.edged_polygon(&hanging, colour, 1.0, Theme::BLACK);
    c.edged_line(pt(left, at.y), at, 2.5, colour);
}

/// A flag beside every airport that reports its weather.
pub(crate) fn metars(c: &mut Canvas<'_>, map: &MapProjection, reports: &[Metar]) {
    let shown = map.rect.inset(12.0);
    for metar in reports.iter().take(150) {
        let at = map.project(metar.at.lat_deg, metar.at.lon_deg);
        if shown.contains(at) {
            flag(c, pt(at.x - 9.0, at.y - 5.0), conditions(metar));
        }
    }
}

/// A flash about `at`.
pub(crate) fn bolt(c: &mut Canvas<'_>, at: Point, size: f32) {
    let shape = [
        [0.25, -1.0],
        [-0.55, 0.15],
        [-0.02, 0.15],
        [-0.3, 1.0],
        [0.6, -0.2],
        [0.06, -0.2],
    ];
    let shape = shape.map(|[x, y]| pt(at.x + x * size, at.y + y * size));
    c.edged_polygon(&shape, Theme::YELLOW, 1.0, Theme::BLACK);
}

/// The lightning strikes.
pub(crate) fn strikes(c: &mut Canvas<'_>, map: &MapProjection, places: &[LatLon]) {
    for at in places.iter().take(400) {
        let at = map.project(at.lat_deg, at.lon_deg);
        if map.rect.contains(at) {
            bolt(c, at, 9.0);
        }
    }
}

/// The pilots' reports.
pub(crate) fn pilot_reports(c: &mut Canvas<'_>, map: &MapProjection, reports: &[PilotReport]) {
    let shown = map.rect.inset(12.0);
    for report in reports.iter().take(150) {
        let at = map.project(report.at.lat_deg, report.at.lon_deg);
        if shown.contains(at) {
            pilot_report(c, at, report.of);
        }
    }
}

const NONE: Rgba8 = Rgba8::rgb(70, 140, 230);
const LIGHT: Rgba8 = Rgba8::rgb(80, 220, 60);
const MODERATE: Rgba8 = Rgba8::rgb(255, 150, 30);
const SEVERE: Rgba8 = Rgba8::rgb(255, 70, 40);

const fn colour(how: Intensity) -> Rgba8 {
    match how {
        Intensity::Negligible => NONE,
        Intensity::Trace | Intensity::TraceToLight | Intensity::Light => LIGHT,
        Intensity::LightToModerate | Intensity::Moderate => MODERATE,
        Intensity::ModerateToSevere | Intensity::Severe | Intensity::Extreme => SEVERE,
    }
}

/// The symbol of what a pilot reported, on a black disc.
pub(crate) fn pilot_report(c: &mut Canvas<'_>, at: Point, of: Reported) {
    c.disc(at, 12.0, Rgba8::rgb(120, 124, 128));
    c.disc(at, 11.0, Theme::BLACK);
    match of {
        Reported::Icing(Intensity::Negligible) | Reported::Turbulence(Intensity::Negligible) => {
            c.ring(at, 5.5, 2.2, NONE);
            c.line(
                pt(at.x - 6.5, at.y + 6.5),
                pt(at.x + 6.5, at.y - 6.5),
                2.0,
                NONE,
            );
        }
        Reported::Icing(how) => ice(c, at, how),
        Reported::Sky(cover) => sky(c, at, cover),
        Reported::Turbulence(how) => bumps(c, at, how),
    }
}

/// A bowl with teeth, the more the heavier the ice; a stem below it for the full degrees.
fn ice(c: &mut Canvas<'_>, at: Point, how: Intensity) {
    let paint = colour(how);
    let (teeth, stem): (&[f32], bool) = match how {
        Intensity::Trace => (&[], false),
        Intensity::TraceToLight => (&[0.0], false),
        Intensity::Light => (&[0.0], true),
        Intensity::LightToModerate => (&[-1.8, 1.8], false),
        Intensity::Moderate => (&[-1.8, 1.8], true),
        Intensity::ModerateToSevere => (&[-2.8, 0.0, 2.8], false),
        _ => (&[-2.8, 0.0, 2.8], true),
    };
    let bowl = [
        [-5.6, -5.0],
        [-5.6, 2.0],
        [-3.6, 4.4],
        [3.6, 4.4],
        [5.6, 2.0],
        [5.6, -5.0],
    ];
    c.path(&bowl.map(|[x, y]| pt(at.x + x, at.y + y)), 1.9, paint);
    for x in teeth {
        c.line(
            pt(at.x + x, at.y - 4.0),
            pt(at.x + x, at.y + 4.4),
            1.5,
            paint,
        );
    }
    if stem {
        c.line(pt(at.x, at.y + 4.0), pt(at.x, at.y + 8.0), 1.9, paint);
    }
}

fn sky(c: &mut Canvas<'_>, at: Point, cover: SkyCover) {
    const R: f32 = 6.0;
    match cover {
        SkyCover::Unknown => c.ring(at, R, 2.0, NONE),
        SkyCover::Clear => c.ring(at, R, 2.0, LIGHT),
        SkyCover::Few => {
            c.ring(at, R, 2.0, LIGHT);
            c.line(pt(at.x, at.y - R), pt(at.x, at.y + R), 2.0, LIGHT);
        }
        SkyCover::Scattered => {
            c.ring(at, R, 2.0, MODERATE);
            let half: Vec<Point> = (0..=8_u8)
                .map(|step| {
                    let angle = f32::from(step) / 8.0 * std::f32::consts::PI;
                    sim_glass::polar(at, R, angle)
                })
                .collect();
            c.polygon(&half, MODERATE);
        }
        SkyCover::Broken => c.disc(at, R + 1.0, MODERATE),
        SkyCover::Overcast => c.disc(at, R + 1.0, SEVERE),
        SkyCover::InCloud => {
            c.disc(at, R + 1.0, SEVERE);
            for side in [-3.2_f32, 3.2] {
                let from = pt(at.x - side, at.y - 3.2);
                c.line(from, pt(at.x + side, at.y + 3.2), 2.0, Theme::BLACK);
            }
        }
    }
}

/// Peaks, the more and the fuller the worse the turbulence.
fn bumps(c: &mut Canvas<'_>, at: Point, how: Intensity) {
    let paint = colour(how);
    let peak = |c: &mut Canvas<'_>, top: f32, feet: f32| {
        let mut points = vec![
            pt(at.x - 5.0, at.y + top + 7.0),
            pt(at.x, at.y + top),
            pt(at.x + 5.0, at.y + top + 7.0),
        ];
        if feet > 0.0 {
            points.insert(0, pt(at.x - 5.0 - feet, at.y + top + 7.0));
            points.push(pt(at.x + 5.0 + feet, at.y + top + 7.0));
        }
        c.path(&points, 2.0, paint);
    };
    let base = |top: f32| {
        [
            pt(at.x - 5.5, at.y + top + 7.0),
            pt(at.x, at.y + top),
            pt(at.x + 5.5, at.y + top + 7.0),
        ]
    };
    match how {
        Intensity::LightToModerate => c.outline(&base(-4.0), 2.0, paint),
        Intensity::Moderate => peak(c, -4.0, 2.4),
        Intensity::ModerateToSevere => {
            peak(c, -7.0, 0.0);
            c.outline(&base(-1.0), 2.0, paint);
        }
        Intensity::Severe => {
            peak(c, -7.0, 2.0);
            peak(c, -1.0, 2.0);
        }
        Intensity::Extreme => {
            peak(c, -7.0, 0.0);
            c.polygon(&base(-1.0), paint);
        }
        _ => peak(c, -4.0, 0.0),
    }
}
