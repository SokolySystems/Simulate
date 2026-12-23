//! What lies at the place on the map that is being looked at.

use sim_glass::{Align, MapProjection, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::earth::{LatLon, wrap_360};
use sim3x_avionics::navdata::{Airspace, NavPoint};

use super::super::View;
use super::super::act::{Act, MapAct, PointFor};
use super::super::fields::enroute;
use super::super::popup::mark_here;
use super::super::style::{bold, compass, distance, plain};

/// How far from the pointer a symbol still counts as touched, pixels.
const REACH_PX: f32 = 20.0;

/// Something on the map.
enum Feature<'a> {
    Point(&'a NavPoint),
    Traffic(Vec<String>),
    Weather(&'a sim3x_avionics::sensed::Metar),
    Advisory(&'a str),
    Obstacle(Vec<String>),
    Airspace(&'a Airspace),
}

/// Whether `at` lies inside `outline`.
pub(super) fn inside(outline: &[LatLon], at: LatLon) -> bool {
    let next = outline.iter().cycle().skip(1);
    outline.iter().zip(next).fold(false, |inside, (a, b)| {
        let spans = (a.lat_deg > at.lat_deg) != (b.lat_deg > at.lat_deg);
        let part = (at.lat_deg - a.lat_deg) / (b.lat_deg - a.lat_deg);
        let crosses = spans && at.lon_deg < a.lon_deg + part * (b.lon_deg - a.lon_deg);
        inside != crosses
    })
}

/// Everything at the pointer, the nearest first.
fn at_pointer<'a>(view: &View<'a>, map: &MapProjection, at: LatLon) -> Vec<Feature<'a>> {
    let suite = view.suite;
    let pointer = map.project(at.lat_deg, at.lon_deg);
    let apart = |place: LatLon| {
        let p = map.project(place.lat_deg, place.lon_deg);
        (p.x - pointer.x).hypot(p.y - pointer.y)
    };
    let mut found = Vec::new();
    for track in &suite.hazards.traffic {
        if apart(track.traffic.at) < REACH_PX {
            let above = track.above_ft.map_or_else(
                || "Altitude unknown".to_owned(),
                |ft| format!("{ft:+.0} FT"),
            );
            found.push(Feature::Traffic(vec![
                format!("Traffic {}", track.traffic.ident),
                format!("{above}   {:.1} NM", track.distance_nm),
                format!("{:.0} KT", track.traffic.ground_speed_kt),
            ]));
        }
    }
    let planned = suite.fms.plan.points.iter().map(|p| &p.point);
    let points = planned
        .chain(&view.cache.around.points)
        .chain(&suite.fms.user_points);
    let mut near: Vec<(&NavPoint, f32)> = points
        .map(|point| (point, apart(point.at)))
        .filter(|(_, px)| *px < REACH_PX)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut named: Vec<&str> = Vec::new();
    for (point, _) in near {
        if !named.contains(&point.ident.as_str()) {
            named.push(&point.ident);
            found.push(Feature::Point(point));
        }
    }
    if let Some(weather) = &suite.sensed.weather {
        let metars = weather.metars.iter().filter(|m| apart(m.at) < REACH_PX);
        found.extend(metars.map(Feature::Weather));
        let over = weather.advisories.iter().filter(|a| inside(&a.outline, at));
        found.extend(over.map(|advisory| Feature::Advisory(&advisory.text)));
    }
    for obstacle in &view.cache.around.obstacles {
        if apart(obstacle.at) < REACH_PX {
            found.push(Feature::Obstacle(vec![
                "Obstacle".to_owned(),
                format!("{:.0} FT MSL", obstacle.top_msl_ft),
                format!("{:.0} FT AGL", obstacle.height_ft),
            ]));
        }
    }
    let spaces = view.cache.around.airspaces.iter();
    found.extend(
        spaces
            .filter(|s| inside(&s.outline, at))
            .map(Feature::Airspace),
    );
    found
}

/// The kind, the name and the lines a box over the map says about a feature.
fn told(feature: &Feature<'_>) -> (&'static str, String, Vec<String>) {
    match feature {
        Feature::Point(point) => ("Waypoint", point.ident.clone(), Vec::new()),
        Feature::Traffic(lines) => ("Traffic", first(lines), lines.clone()),
        Feature::Obstacle(lines) => ("Obstacle", "Obstacle".to_owned(), lines.clone()),
        Feature::Weather(metar) => {
            let name = format!("{} METAR", metar.ident);
            ("Weather Info", name, vec![metar.text.clone()])
        }
        Feature::Advisory(text) => {
            let name = text.split_whitespace().take(2).collect::<Vec<_>>();
            ("Weather Info", name.join(" "), vec![(*text).to_owned()])
        }
        Feature::Airspace(space) => {
            let limits = format!("{:.0} - {:.0} FT", space.floor_ft, space.ceiling_ft);
            (
                "Airspace",
                space.name.clone(),
                vec![space.name.clone(), limits],
            )
        }
    }
}

fn first(lines: &[String]) -> String {
    lines.first().cloned().unwrap_or_default()
}

/// The pointer and what it points at.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let look = &view.state.map;
    let Some(at) = look.cursor else { return };
    let features = at_pointer(view, map, at);
    let chosen = look.feature % features.len().max(1);
    let feature = features.get(chosen);
    // The pointer stands on what it found.
    let on = match feature {
        Some(Feature::Point(point)) => point.at,
        Some(Feature::Weather(metar)) => metar.at,
        _ => at,
    };
    let pointer = map.project(on.lat_deg, on.lon_deg);
    let from = look.measured_from;
    if let Some(from) = from {
        let start = map.project(from.lat_deg, from.lon_deg);
        let ends = [start, pointer];
        super::chart_frame::dashed(ui.canvas, &ends, 2.0, Theme::WHITE);
        ui.canvas.disc(start, 4.0, Theme::WHITE);
    }
    arrow(ui, pointer);
    let strip = Rect::new(map.rect.x, map.rect.bottom() - 62.0, map.rect.w, 62.0);
    ui.canvas.fill(strip, Theme::PANEL);
    ui.canvas.line(
        pt(strip.x, strip.y),
        pt(strip.right(), strip.y),
        1.5,
        Theme::EDGE,
    );
    ui.hit(strip, Act::Nothing);
    let half = strip.w * 0.5;
    let button = Rect::new(strip.x + 4.0, strip.y + 5.0, half - 8.0, 52.0);
    name(ui, button, feature, features.len() > 1);
    place(ui, view, strip, half, (from, on));
    if let Some(feature) = feature {
        let (_, _, lines) = told(feature);
        if !lines.is_empty() {
            balloon(ui, map.rect, pointer, &lines);
        }
    }
}

/// The button that names the feature; the arrows beside it turn to the next.
fn name(ui: &mut Ui<'_, '_, Act>, button: Rect, feature: Option<&Feature<'_>>, more: bool) {
    let (kind, words, _) = feature.map_or(("Map", "No Feature".to_owned(), Vec::new()), told);
    ui.button_body(button, sim_glass::ButtonLook::default());
    let middle = button.centre();
    ui.canvas.text(
        pt(middle.x, button.y + 15.0),
        bold(10.0, Theme::LABEL),
        kind,
    );
    ui.canvas.text_within(
        pt(middle.x, button.y + 35.0),
        bold(14.0, Theme::CYAN),
        button.w - 64.0,
        &words,
    );
    if let Some(Feature::Point(point)) = feature {
        ui.hit(
            button,
            Act::Take(PointFor::Look, Box::new((*point).clone())),
        );
    }
    if !more {
        return;
    }
    for side in [-1.0_f32, 1.0] {
        let x = middle.x + side * (button.w / 2.0 - 16.0);
        let shape = [
            pt(x + side * 8.0, middle.y),
            pt(x - side * 6.0, middle.y - 10.0),
            pt(x - side * 6.0, middle.y + 10.0),
        ];
        ui.canvas.polygon(&shape, Theme::GREEN);
        let press = Rect::centred(pt(x, middle.y), 34.0, button.h);
        ui.hit(press, Act::Map(MapAct::NextFeature));
    }
}

/// Bearing, distance, time and the place itself, which stores a waypoint when pressed.
fn place(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    strip: Rect,
    half: f32,
    (from, on): (Option<LatLon>, LatLon),
) {
    let suite = view.suite;
    let start = from.or(suite.sensed.gps.map(|fix| fix.at));
    let x = strip.x + half + 6.0;
    if let Some(start) = start {
        let bearing = wrap_360(start.course_deg(on) - suite.flight.variation_deg);
        let nm = start.distance_nm(on);
        let speed = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
        let time = if speed > 5.0 && from.is_none() {
            enroute(nm / speed * 3_600.0)
        } else {
            "__:__".to_owned()
        };
        let lines = [
            format!("{}°", compass(bearing)),
            format!("{} NM", distance(nm)),
            time,
        ];
        for (index, line) in (0_u8..).zip(lines) {
            let y = strip.y + 13.0 + f32::from(index) * 18.0;
            ui.canvas
                .text(pt(x, y), bold(11.0, Theme::WHITE).left(), &line);
        }
    }
    let button = Rect::new(x + 74.0, strip.y + 5.0, strip.right() - x - 78.0, 52.0);
    ui.button_body(button, sim_glass::ButtonLook::default());
    let elevation = view.db.terrain_ft(on);
    let height = elevation.map_or_else(|| "___".to_owned(), |ft| format!("{ft:.0}"));
    let [north, east] = written(on);
    for (index, line) in (0_u8..).zip([north, east]) {
        let at = pt(button.centre().x, button.y + 11.0 + f32::from(index) * 15.0);
        ui.canvas.text(at, plain(11.0, Theme::WHITE), &line);
    }
    ui.canvas.runs(
        pt(button.centre().x, button.y + 42.0),
        Align::Centre,
        &[
            (bold(10.5, Theme::WHITE), &height),
            (bold(8.0, Theme::WHITE), "FT MSL"),
        ],
    );
    ui.hit(button, mark_here(view, on));
}

/// A latitude and a longitude in degrees and minutes.
pub(crate) fn written(at: LatLon) -> [String; 2] {
    let part = |deg: f64, [plus, minus]: [char; 2], figures: usize| {
        let letter = if deg < 0.0 { minus } else { plus };
        let minutes = (deg.abs() * 60_000.0).round() / 1_000.0;
        let whole = (minutes / 60.0).floor();
        let rest = minutes - whole * 60.0;
        format!("{letter}{whole:0figures$.0}°{rest:06.3}'")
    };
    [
        part(at.lat_deg, ['N', 'S'], 2),
        part(at.lon_deg, ['E', 'W'], 3),
    ]
}

/// The white box with what is known of the feature, clear of the pointer.
fn balloon(ui: &mut Ui<'_, '_, Act>, rect: Rect, pointer: Point, lines: &[String]) {
    let style = plain(11.0, Theme::BLACK);
    let wide = (rect.w * 0.62).min(340.0);
    let mut text = Vec::new();
    for line in lines {
        text.extend(super::super::forms::wrapped(ui, style, wide - 16.0, line));
    }
    text.truncate(8);
    let tall = text.len() as f32 * 15.0 + 10.0;
    let x = (pointer.x - wide / 2.0).clamp(rect.x + 52.0, rect.right() - wide - 52.0);
    let above = pointer.y - tall - 26.0;
    let y = if above > rect.y + 4.0 {
        above
    } else {
        pointer.y + 26.0
    };
    let plate = Rect::new(x, y, wide, tall);
    ui.canvas.fill(plate, Theme::WHITE);
    ui.canvas.frame(plate, 1.5, Theme::BLACK);
    for (index, line) in text.iter().enumerate() {
        let at = pt(plate.x + 8.0, plate.y + 13.0 + index as f32 * 15.0);
        ui.canvas.text_within(at, style.left(), wide - 16.0, line);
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
