//! The map with a flight plan over it that is being changed.

use sim_glass::{ButtonLook, GlassError, MapProjection, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::earth::LatLon;

use super::super::super::View;
use super::super::super::act::{Act, DraftAct, MapAct};
use super::super::super::detail::Shows;
use super::super::super::draft::Draft;
use super::super::super::forms::{self, Tile};
use super::super::super::painter::Painter;
use super::super::super::style::{bold, plain};
use super::super::super::symbols::{self, Ground};
use super::super::chart_frame::{self, Framing};
use super::super::{layers, map};

/// Height of the strip with the buttons.
const FOOT_H: f32 = 58.0;
/// Size of a box with a waypoint in it.
const BOX: [f32; 2] = [118.0, 36.0];

/// The page.
pub(in super::super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
    draft: &Draft,
) -> Result<Option<MapProjection>, GlassError> {
    let (chart, foot) = area.split_bottom(FOOT_H);
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect: chart,
        range_nm,
        ahead: false,
    };
    p.scene(|ui| buttons(ui, view, foot, draft))?;
    let Some(map) = chart_frame::frame(view.suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, chart))?;
        return Ok(None);
    };
    p.map(chart_frame::ground(view, "page", map));
    map::under(p, view, &map)?;
    map::over(p, view, &map)?;
    p.scene(|ui| {
        ui.hit(chart, Act::Draft(DraftAct::Touch));
        let zooms = [1, -1].map(|steps| Act::Map(MapAct::Zoom(steps)));
        chart_frame::zoom_buttons(ui, chart, zooms);
        ui.clip(chart, |ui| {
            route(ui, view, &map, draft);
            boxes(ui, view, &map, draft);
        });
    })?;
    Ok(Some(map))
}

/// The legs, cyan and the selected one white, and the waypoints.
fn route(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection, draft: &Draft) {
    let ground = Shows::on(view, map).ground();
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    let points = &draft.plan.points;
    let legs = (1..).zip(points.iter().zip(points.iter().skip(1)));
    for (index, (a, b)) in legs {
        let ends = [a.point.at, b.point.at].map(place);
        let pulled = draft.pulled.filter(|(leg, _)| *leg == index);
        let selected = draft.leg == Some(index) || pulled.is_some();
        let colour = if selected { Theme::WHITE } else { Theme::CYAN };
        let mut line = |a: Point, b: Point| ui.canvas.edged_line(a, b, 4.0, colour);
        let [from, to] = ends;
        if let Some((_, at)) = pulled {
            line(from, place(at));
            line(place(at), to);
        } else {
            line(from, to);
        }
    }
    for planned in points {
        let at = place(planned.point.at);
        if map.rect.inset(4.0).contains(at) {
            symbols::known(ui.canvas, view.db, (at, 10.5), &planned.point, ground);
            let above = pt(at.x + 6.0, at.y - 20.0);
            let name = &planned.point.ident;
            layers::label(ui.canvas, (above, 11.5), Theme::CYAN, name, ground);
        }
    }
}

/// The waypoints there are where the map was touched, in boxes beside the place.
fn boxes(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection, draft: &Draft) {
    let Some((at, points)) = &draft.offered else {
        return;
    };
    let at = map.project(at.lat_deg, at.lon_deg);
    ui.canvas.ring(at, 14.0, 2.0, Theme::WHITE);
    let [w, h] = BOX;
    let step = h + forms::GAP;
    let tall = step * points.len() as f32;
    let right = at.x + 26.0 + w < map.rect.right();
    let x = if right { at.x + 26.0 } else { at.x - 26.0 - w };
    let top = (at.y - tall / 2.0).clamp(map.rect.y, (map.rect.bottom() - tall).max(map.rect.y));
    for (index, point) in points.iter().enumerate() {
        let cell = Rect::new(x, top + index as f32 * step, w, h);
        ui.button_body(cell, ButtonLook::default());
        let y = cell.centre().y;
        let symbol = (pt(cell.x + 18.0, y), 9.0);
        symbols::known(ui.canvas, view.db, symbol, point, Ground::Coloured);
        let ident = bold(13.0, Theme::CYAN).left();
        ui.canvas
            .text_within(pt(cell.x + 36.0, y), ident, w - 42.0, &point.ident);
        let insert = DraftAct::Insert(Box::new(point.clone()));
        ui.hit(cell, Act::Draft(insert));
    }
}

/// The foot: where the next waypoint goes, saving and giving up.
fn buttons(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, foot: Rect, draft: &Draft) {
    ui.canvas.fill(foot, Theme::PANEL);
    let foot = foot.inset(4.0);
    let (cancel, rest) = foot.split_left(104.0);
    let (words, save) = rest.split_left(rest.w - 104.0);
    let points = &draft.plan.points;
    let ident = |index: usize| points.get(index).map_or("", |p| p.point.ident.as_str());
    let into = match draft.leg {
        Some(leg) => format!(
            "Insert into {} - {}",
            ident(leg.saturating_sub(1)),
            ident(leg)
        ),
        None if points.is_empty() => "Touch the first waypoint".to_owned(),
        None => format!("Add after {}", ident(points.len() - 1)),
    };
    let middle = words.centre();
    let title = bold(12.5, Theme::WHITE);
    ui.canvas.text_within(
        pt(middle.x, middle.y - 10.0),
        title,
        words.w - 12.0,
        &draft.plan.title(),
    );
    let (note, colour) = match view.state.refused {
        Some(why) => (why, Theme::YELLOW),
        None => (into.as_str(), Theme::LABEL),
    };
    let under = pt(middle.x, middle.y + 11.0);
    ui.canvas
        .text_within(under, plain(11.5, colour), words.w - 12.0, note);
    Tile::new("Cancel", Act::Draft(DraftAct::Cancel)).draw(ui, cancel);
    Tile::new("Save", Act::Draft(DraftAct::Save))
        .enabled(draft.changed())
        .draw(ui, save);
}
