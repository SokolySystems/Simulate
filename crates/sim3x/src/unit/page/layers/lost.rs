//! The aircraft while the satellites give no position.

use sim_glass::{Canvas, MapProjection, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;

use super::super::super::style::bold;
use super::super::super::symbols;

/// Half the side of the square over the aircraft, pixels.
const HALF: f32 = 23.0;
/// The square, which lets the aircraft and the ground show through.
const VEIL: Rgba8 = Theme::with_alpha(Rgba8::rgb(150, 24, 20), 130);

/// The two diagonals of `r` in red.
pub(crate) fn crossed(c: &mut Canvas<'_>, r: Rect, width: f32) {
    let (left, right) = ([r.x, r.right()], [r.right(), r.x]);
    for [from, to] in [left, right] {
        c.line(pt(from, r.y), pt(to, r.bottom()), width, Theme::RED);
    }
}

/// The aircraft where it was last known to be, crossed out, with the name of what is
/// missing.
pub(super) fn draw(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let Some(last) = suite.flight.last_fix else {
        return;
    };
    let at = map.project(last.at.lat_deg, last.at.lon_deg);
    if !map.rect.contains(at) {
        return;
    }
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let nose = heading.map_or(last.track_deg, |deg| deg + suite.flight.variation_deg);
    symbols::ownship(c, at, map.screen_angle(nose), 18.0);
    let square = Rect::centred(at, HALF * 2.0, HALF * 2.0);
    c.fill(square, VEIL);
    crossed(c, square, 3.0);
    for (dx, dy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
        c.text(pt(at.x + dx, at.y + dy), bold(16.0, Theme::BLACK), "GPS");
    }
    c.text(at, bold(16.0, Theme::YELLOW), "GPS");
}
