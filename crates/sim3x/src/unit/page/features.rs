//! The pointer on the map, and what is known of the thing it points at.

mod found;

use sim_glass::{Align, ButtonLook, Canvas, MapProjection, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::earth::{LatLon, wrap_360};
use sim3x_avionics::navdata::NavPoint;

use super::super::View;
use super::super::act::{Act, MapAct, PointFor, Popup};
use super::super::detail::Shows;
use super::super::pad::place::unnamed;
use super::super::popup::mark_here;
use super::super::position::written;
use super::super::style::{bold, compass, distance, plain};
use super::super::symbols::{self, Ground};

use found::Feature;
pub(crate) use found::inside;

/// Height of the strip along the foot of the map.
const STRIP_H: f32 = 62.0;

/// How much of a map's foot is taken while something is looked at.
pub(super) const fn strip_h(view: &View<'_>) -> f32 {
    if view.state.map.points() {
        STRIP_H
    } else {
        0.0
    }
}

/// The pointer and what it points at.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let look = &view.state.map;
    // The pointer stands on the aircraft until the pilot moves it.
    let here = view.suite.sensed.gps.map(|fix| fix.at);
    let Some(at) = look.cursor.or(here.filter(|_| look.measuring)) else {
        return;
    };
    let features = found::found(view, map, at);
    let feature = features.get(chosen(view, features.len()));
    // The pointer stands on what it found.
    let on = feature.and_then(Feature::at).unwrap_or(at);
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    let pointer = place(on);
    let ground = Shows::on(view, map).ground();
    if let Some(feature) = feature {
        light(ui.canvas, view, map, feature, ground);
    }
    if let Some(from) = look.measured_from {
        measured(ui.canvas, [place(from), pointer], ground);
    }
    arrow(ui, pointer);
    let strip = Rect::new(map.rect.x, map.rect.bottom() - STRIP_H, map.rect.w, STRIP_H);
    ui.canvas.fill(strip, Theme::PANEL);
    let edge = [pt(strip.x, strip.y), pt(strip.right(), strip.y)];
    ui.canvas.path(&edge, 1.5, Theme::EDGE);
    ui.hit(strip, Act::Nothing);
    let (left, right) = strip.split_left(strip.w * 0.5);
    name(ui, view, left.inset(4.0), (feature, features.len() > 1));
    let start = look.measured_from.or(here);
    facts(ui, view, right.inset(4.0), start, on);
    if look.measuring {
        let button = Rect::new(strip.x + 4.0, strip.y - 68.0, 74.0, 64.0);
        reference(ui, button, on);
    }
    // Zooming can leave the pointer beside the map.
    let shown = feature.filter(|_| map.rect.contains(pointer));
    if let Some(feature) = shown {
        balloon(ui, map.rect, pointer, &feature.lines());
    }
}

/// The waypoints at a place on the map, the nearest first.
pub(crate) fn waypoints_at(view: &View<'_>, map: &MapProjection, at: LatLon) -> Vec<NavPoint> {
    let there = found::found(view, map, at).into_iter();
    let points = there.filter_map(|feature| match feature {
        Feature::Point(point) => Some(point.clone()),
        _ => None,
    });
    points.collect()
}

/// The waypoint the pointer is on: of several things there the one being looked at first,
/// and of a bare place a waypoint made there.
pub(crate) fn pointed(view: &View<'_>, map: &MapProjection) -> Option<NavPoint> {
    let at = view.state.map.cursor?;
    let mut there = found::found(view, map, at);
    let first = chosen(view, there.len()).min(there.len());
    there.rotate_left(first);
    let point = there.into_iter().find_map(|feature| match feature {
        Feature::Point(point) => Some(point.clone()),
        _ => None,
    });
    Some(point.unwrap_or_else(|| unnamed(at, view.db)))
}

/// Which of `count` things at the pointer is looked at.
fn chosen(view: &View<'_>, count: usize) -> usize {
    let count = i32::try_from(count).unwrap_or(1).max(1);
    usize::try_from(view.state.map.feature.rem_euclid(count)).unwrap_or(0)
}

/// Sets a feature off from what lies round it.
fn light(
    c: &mut Canvas<'_>,
    view: &View<'_>,
    map: &MapProjection,
    feature: &Feature<'_>,
    ground: Ground,
) {
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    match feature {
        Feature::Airway(leg) => {
            let [from, to] = leg.ends.each_ref().map(|end| place(end.at));
            c.edged_line(from, to, 3.0, ground.ink());
        }
        Feature::Sky(part) if part.area.is_some() => {
            if let Some(area) = part.area {
                super::layers::chosen_advisory(c, map, area);
            }
        }
        Feature::Point(point) => {
            let at = place(point.at);
            c.disc(at, 18.0, Theme::BLACK);
            c.disc(at, 16.5, Theme::WHITE);
            symbols::known(c, view.db, (at, 11.0), point, Ground::Coloured);
        }
        _ => {
            if let Some(at) = feature.at() {
                c.ring(place(at), 16.5, 5.0, Theme::BLACK);
                c.ring(place(at), 16.5, 2.6, Theme::WHITE);
            }
        }
    }
}

/// The dotted line between the two points a distance is measured between.
fn measured(c: &mut Canvas<'_>, ends: [Point; 2], ground: Ground) {
    c.path(&ends, 3.4, ground.edge());
    super::chart_frame::dotted(c, &ends, 2.4, ground.ink());
}

/// The button that measures from the place of the pointer.
fn reference(ui: &mut Ui<'_, '_, Act>, button: Rect, on: LatLon) {
    const PIN: Rgba8 = Rgba8::rgb(96, 186, 236);
    ui.button_body(button, ButtonLook::default());
    let at = pt(button.centre().x, button.y + 22.0);
    ui.canvas.placed(at, 0.7, |c| {
        c.line(pt(0.0, 2.0), pt(0.0, 13.0), 1.8, Theme::LABEL);
        c.line(pt(-7.0, 2.0), pt(7.0, 2.0), 3.0, PIN);
        c.fill(Rect::centred(pt(0.0, -4.0), 7.0, 10.0), PIN);
        c.line(pt(-6.0, -10.0), pt(6.0, -10.0), 3.0, PIN);
    });
    let words = pt(button.centre().x, button.bottom() - 13.0);
    ui.canvas.text(words, bold(12.0, Theme::WHITE), "Set Ref");
    ui.hit(button, Act::Map(MapAct::Reference(on)));
}

/// The kind and the name of the feature, between the arrows that turn to the others at the
/// same place.
fn name(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    cell: Rect,
    (feature, more): (Option<&Feature<'_>>, bool),
) {
    const ARROW_W: f32 = 44.0;
    let (back, rest) = cell.split_left(ARROW_W);
    let (middle, on) = rest.split_left(rest.w - ARROW_W);
    let colour = if more { Theme::GREEN } else { Theme::DISABLED };
    for (button, side, by) in [(back, -1.0_f32, -1), (on, 1.0, 1)] {
        ui.button_body(button, ButtonLook::default().enabled(more));
        let at = button.centre();
        let shape = [
            pt(at.x + side * 7.0, at.y),
            pt(at.x - side * 6.0, at.y - 10.0),
            pt(at.x - side * 6.0, at.y + 10.0),
        ];
        ui.canvas.polygon(&shape, colour);
        if more {
            ui.hit(button, Act::Map(MapAct::TurnFeature(by)));
        }
    }
    ui.button_body(middle, ButtonLook::default());
    let (kind, words) = feature.map_or_else(|| ("Map", "No Feature".to_owned()), Feature::named);
    let at = middle.centre();
    let lines = [
        (pt(at.x, middle.y + 16.0), bold(12.0, Theme::WHITE), kind),
        (
            pt(at.x, middle.y + 37.0),
            bold(14.0, Theme::CYAN),
            words.as_str(),
        ),
    ];
    for (at, style, text) in lines {
        ui.canvas.text_within(at, style, middle.w - 10.0, text);
    }
    let Some(feature) = feature else { return };
    let act = match feature {
        Feature::Point(point) => Act::Take(PointFor::Look, Box::new((*point).clone())),
        Feature::Sky(part) => part.open(view.db),
        _ => Act::Open(Popup::Feature(Box::new(feature.told()))),
    };
    ui.hit(middle, act);
}

/// Hours, minutes and seconds.
fn time_to(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02}",
        whole / 3_600,
        whole / 60 % 60,
        whole % 60
    )
}

/// Bearing, distance and time to the feature, and its place, which stores a waypoint when
/// it is pressed.
fn facts(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, cell: Rect, start: Option<LatLon>, on: LatLon) {
    let suite = view.suite;
    let (words, button) = cell.split_left(cell.w * 0.5);
    if let Some(start) = start {
        let bearing = wrap_360(start.course_deg(on) - suite.flight.variation_deg);
        let nm = start.distance_nm(on);
        let speed = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
        let time = if speed > 5.0 {
            time_to(nm / speed * 3_600.0)
        } else {
            "__:__:__".to_owned()
        };
        let (big, small) = (bold(13.0, Theme::WHITE), bold(8.5, Theme::WHITE));
        let line = pt(words.x + 4.0, words.y + 16.0);
        let (bearing, far) = (compass(bearing), distance(nm));
        ui.canvas
            .runs(line, Align::Left, &[(big, &bearing), (small, "°M")]);
        let line = pt(words.right() - 8.0, words.y + 16.0);
        ui.canvas
            .runs(line, Align::Right, &[(big, &far), (small, "NM")]);
        ui.canvas
            .text(pt(words.centre().x, words.y + 37.0), big, &time);
    }
    ui.button_body(button, ButtonLook::default());
    let elevation = view.db.terrain_ft(on);
    let height = elevation.map_or_else(|| "___".to_owned(), |ft| format!("{ft:.0}"));
    for (index, line) in (0_u8..).zip(written(on, view.suite.settings.position)) {
        let at = pt(button.centre().x, button.y + 11.0 + f32::from(index) * 15.0);
        ui.canvas.text(at, plain(11.5, Theme::CYAN), &line);
    }
    ui.canvas.runs(
        pt(button.centre().x, button.y + 43.0),
        Align::Centre,
        &[
            (bold(11.0, Theme::CYAN), &height),
            (bold(8.0, Theme::CYAN), "FT "),
            (bold(11.0, Theme::CYAN), "MSL"),
        ],
    );
    ui.hit(button, mark_here(view, on));
}

/// The white box with what is known of the feature, clear of the pointer.
fn balloon(ui: &mut Ui<'_, '_, Act>, rect: Rect, pointer: Point, lines: &[String]) {
    const LINE: f32 = 16.0;
    let style = bold(11.5, Theme::BLACK);
    let widest = (rect.w * 0.55).min(320.0);
    let mut text = Vec::new();
    for line in lines {
        text.extend(super::super::forms::wrapped(ui, style, widest, line));
    }
    text.truncate(8);
    let widths = text.iter().map(|line| ui.canvas.width(style, line));
    let wide = widths.fold(60.0, f32::max).min(widest) + 18.0;
    let tall = text.len() as f32 * LINE + 8.0;
    let x = (pointer.x - wide / 2.0).clamp(rect.x + 52.0, rect.right() - wide - 52.0);
    let above = pointer.y - tall - 26.0;
    let y = if above > rect.y + 4.0 {
        above
    } else {
        pointer.y + 30.0
    };
    let plate = Rect::new(x, y, wide, tall);
    ui.canvas.fill(plate, Theme::WHITE);
    ui.canvas.frame(plate, 1.5, Theme::BLACK);
    for (index, line) in text.iter().enumerate() {
        let at = pt(
            plate.centre().x,
            plate.y + 4.0 + (index as f32 + 0.5) * LINE,
        );
        ui.canvas.text_within(at, style, widest, line);
    }
}

fn arrow(ui: &mut Ui<'_, '_, Act>, tip: Point) {
    let shape = [
        tip,
        pt(tip.x + 5.0, tip.y + 17.0),
        pt(tip.x + 9.0, tip.y + 10.0),
        pt(tip.x + 17.0, tip.y + 9.0),
    ];
    ui.canvas
        .edged_polygon(&shape, Theme::WHITE, 1.5, Theme::BLACK);
}
