//! The traffic on the maps, and what the receiver gives of it.

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::METRES_PER_NM;
use sim3x_avionics::sensed::TrafficService;
use sim3x_avionics::suite::hazards::{Threat, TrafficTrack};

use super::super::super::View;
use super::super::super::detail::Shows;
use super::super::super::state::look_ahead_s;
use super::super::scale_nm;
use super::symbol::{self, Mark, Vector};

/// The symbols, their labels and their names can be told apart up to these ranges,
/// nautical miles.
const READABLE_NM: [f64; 3] = [12.0, 5.0, 3.0];
/// Traffic on the ground matters to an aircraft lower than this above it, feet.
const NEAR_GROUND_FT: f64 = 1_500.0;

/// What half of the width of a map spans, nautical miles.
fn half_width_nm(map: &MapProjection) -> f64 {
    map.metres_per_pixel() * f64::from(map.rect.w) / 2.0 / METRES_PER_NM
}

/// The aircraft may meet what stands on the ground.
fn near_ground(suite: &Suite) -> bool {
    let above = suite.flight.above_ground_ft;
    suite.sensed.on_ground || above.is_some_and(|ft| ft < NEAR_GROUND_FT)
}

/// Traffic is drawn on a map of this range.
fn is_drawn(suite: &Suite, range_nm: f64) -> bool {
    let [symbols, ..] = READABLE_NM;
    let setup = &suite.settings.map;
    setup.layers.traffic && setup.traffic.symbols.at(range_nm, symbols)
}

/// The traffic, as the map is set up to show it.
pub(crate) fn draw(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let suite = view.suite;
    let ground = Shows::on(view, map).ground();
    let range_nm = scale_nm(map);
    let Some(fix) = suite.sensed.gps.filter(|_| is_drawn(suite, range_nm)) else {
        return;
    };
    let setup = suite.settings.map.traffic;
    let [_, labels, idents] = READABLE_NM;
    let ends = |track: &TrafficTrack| {
        let [north, east] = track.place_in_nm(look_ahead_s(half_width_nm(map)))?;
        let course = east.atan2(north).to_degrees();
        let end = fix.at.moved(course, north.hypot(east));
        Some(Vector::Relative(map.project(end.lat_deg, end.lon_deg)))
    };
    let shown = map.rect.inset(6.0);
    for track in &suite.hazards.traffic {
        let place = map.project(track.traffic.at.lat_deg, track.traffic.at.lon_deg);
        let hidden = track.threat == Threat::Ground && !near_ground(suite);
        if hidden || !shown.contains(place) {
            continue;
        }
        let label = setup.labels.at(range_nm, labels);
        let vector = if setup.relative_vectors {
            ends(track)
        } else {
            label.then_some(Vector::Absolute)
        };
        let mark = Mark {
            track,
            size: 8.0,
            turned_rad: track.traffic.track_deg.map(|deg| map.screen_angle(deg)),
            vector,
            label,
            ident: setup.idents.at(range_nm, idents),
            chosen: false,
            ground,
            off_scale: false,
        };
        symbol::draw(c, place, &mark);
    }
}

/// What is received of the traffic, beside the zoom buttons of a map that shows it.
pub(crate) fn status(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    if is_drawn(suite, scale_nm(map)) {
        service(c, pt(map.rect.right() - 74.0, map.rect.y + 8.0), suite);
    }
}

/// Two signs, one beneath the other from `corner` on: aircraft that send their own position
/// are heard, and a ground station is.
pub(super) fn service(c: &mut Canvas<'_>, corner: Point, suite: &Suite) {
    const SIDE: f32 = 24.0;
    let given = suite.sensed.traffic_service();
    let full = given == TrafficService::Full;
    let grounds = if full {
        Rgba8::rgb(58, 132, 58)
    } else {
        Rgba8::rgb(38, 41, 46)
    };
    let heard = [given != TrafficService::None, full];
    for (row, heard) in (0_u8..).zip(heard) {
        let y = corner.y + f32::from(row) * (SIDE + 1.0);
        let plate = Rect::new(corner.x, y, SIDE, SIDE);
        c.fill(plate, grounds);
        c.frame(plate, 1.0, Theme::BLACK);
        let at = plate.centre();
        if row == 0 {
            c.disc(pt(at.x - 3.0, at.y), 6.5, Theme::YELLOW);
            c.path(
                &[
                    pt(at.x + 5.0, at.y - 2.0),
                    pt(at.x + 8.0, at.y - 6.0),
                    pt(at.x + 11.0, at.y - 2.0),
                ],
                1.6,
                Theme::YELLOW,
            );
            c.line(
                pt(at.x + 8.0, at.y - 5.0),
                pt(at.x + 8.0, at.y + 6.0),
                1.6,
                Theme::YELLOW,
            );
        } else {
            dish(c, at);
        }
        if !heard {
            for side in [-1.0_f32, 1.0] {
                let from = pt(at.x - side * 8.0, at.y - 8.0);
                let to = pt(at.x + side * 8.0, at.y + 8.0);
                c.line(from, to, 5.0, Theme::BLACK);
                c.line(from, to, 3.0, Theme::WHITE);
            }
        }
    }
}

/// The dish of a ground station.
fn dish(c: &mut Canvas<'_>, at: Point) {
    let bowl: Vec<Point> = (0..=10_u8)
        .map(|step| {
            let angle = 2.3 + f32::from(step) / 10.0 * std::f32::consts::PI;
            sim_glass::polar(pt(at.x - 1.0, at.y - 1.0), 7.5, angle)
        })
        .collect();
    c.polygon(&bowl, Theme::WHITE);
    c.line(
        pt(at.x - 1.0, at.y - 1.0),
        pt(at.x + 6.0, at.y - 6.0),
        1.6,
        Theme::WHITE,
    );
    c.disc(pt(at.x + 6.0, at.y - 6.0), 1.8, Theme::WHITE);
    c.line(
        pt(at.x - 2.0, at.y + 3.0),
        pt(at.x + 3.0, at.y + 9.0),
        2.0,
        Theme::WHITE,
    );
}
