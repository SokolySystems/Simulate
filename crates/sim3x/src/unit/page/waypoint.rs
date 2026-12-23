//! What is known of a waypoint.

mod facts;
mod frequencies;
mod morse;

use sim_glass::{ButtonLook, GlassError, MapProjection, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::navdata::{NavPoint, PointKind, ProcedureKind};

use super::super::View;
use super::super::act::{Act, Entry, ListId, MapAct, PointFor, Popup, Tabs};
use super::super::detail::Shows;
use super::super::fields::magnetic;
use super::super::forms::{self, Row};
use super::super::painter::Painter;
use super::super::popup::{choose_radio, deleting, editing, is_stored};
use super::super::position::written;
use super::super::style::{bold, distance, plain};
use super::super::symbols::{self, Ground};
use super::chart_frame::{self, Framing};
use super::{features, map, runways, weather};

pub(crate) use frequencies::list as frequency_list;

/// Height of the box with the name.
const HEAD_H: f32 = 58.0;
/// Width of the column of tabs.
const TABS_W: f32 = 74.0;

const TABS: [&str; 6] = ["Info", "Freq", "Runway", "Weather", "Proc", "NOTAM"];

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let (head, rest) = area.split_top(HEAD_H);
    let point = view.state.subject(view.suite);
    let airport = point.is_some_and(|point| point.kind == PointKind::Airport);
    let body = if airport {
        rest.split_left(rest.w - TABS_W).0
    } else {
        rest
    };
    p.scene(|ui| {
        ui.canvas.fill(head, Theme::PANEL);
        header(ui, view, head.inset(3.0), point);
        if airport {
            side_tabs(ui, view, Rect::new(body.right(), rest.y, TABS_W, rest.h));
        }
    })?;
    let Some(point) = point else {
        p.scene(|ui| map::words(ui, rest, "Touch above to enter a waypoint"))?;
        return Ok(None);
    };
    let tab = if airport {
        view.state.tab(Tabs::Waypoint)
    } else {
        0
    };
    if tab == 0 {
        return about(p, view, body, point).map(Some);
    }
    p.scene(|ui| {
        ui.canvas.fill(body, Theme::PANEL);
        match tab {
            1 => frequencies::draw(ui, view, body, point),
            2 => runways::draw(ui, view, body, point),
            3 => weather::report(ui, view, body, &point.ident),
            5 => weather::notices(ui, view, body, &point.ident),
            _ => procedures(ui, view, body, point),
        }
    })?;
    Ok(None)
}

/// The identifier and the names, which are pressed to look at another waypoint.
fn header(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, head: Rect, point: Option<&NavPoint>) {
    ui.button_body(head, ButtonLook::default());
    ui.hit(head, Act::Enter(Entry::Point(PointFor::Look)));
    let Some(point) = point else {
        ui.lines(head, "Enter Waypoint", bold(14.0, Theme::CYAN));
        return;
    };
    let detail = view.cache.detail(&point.ident);
    let airport = detail
        .map(|detail| &detail.airport)
        .filter(|_| point.kind == PointKind::Airport);
    let place = (pt(head.x + 24.0, head.centre().y), 11.0);
    symbols::known(ui.canvas, view.db, place, point, Ground::Coloured);
    let left = head.x + 48.0;
    ui.canvas.text(
        pt(left, head.y + 17.0),
        bold(16.0, Theme::CYAN).left(),
        &point.ident,
    );
    let white = plain(11.5, Theme::WHITE);
    ui.canvas.text_within(
        pt(left, head.y + 38.0),
        white.left(),
        head.w * 0.56,
        &point.name,
    );
    let right = head.right() - 10.0;
    ui.canvas.text(
        pt(right, head.y + 17.0),
        white.right(),
        &facts::kind(point, airport),
    );
    ui.canvas.text_within(
        pt(right, head.y + 38.0),
        white.right(),
        head.w * 0.34,
        &facts::whereabouts(point, airport),
    );
}

/// The tabs down the right side.
fn side_tabs(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    ui.canvas.fill(area, Theme::PANEL);
    let chosen = view.state.tab(Tabs::Waypoint);
    for (index, name) in TABS.iter().enumerate() {
        let cell = Rect::new(
            area.x + 2.0,
            area.y + index as f32 * 70.0,
            area.w - 4.0,
            66.0,
        );
        let lit = index == chosen;
        let edge = if lit { Theme::CYAN } else { Theme::EDGE };
        let ground = if lit {
            Theme::WINDOW
        } else {
            Rgba8::rgb(44, 48, 52)
        };
        ui.canvas.rounded(
            cell,
            6.0,
            Some(ground),
            Some((if lit { 2.5 } else { 1.5 }, edge)),
        );
        symbols::tab(ui.canvas, pt(cell.centre().x, cell.y + 26.0), 12.0, index);
        let at = pt(cell.centre().x, cell.bottom() - 12.0);
        ui.canvas.text(at, bold(10.5, Theme::WHITE), name);
        ui.hit(cell, Act::Tab(Tabs::Waypoint, index));
    }
}

/// The map round the waypoint and where it is.
fn about(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
    point: &NavPoint,
) -> Result<MapProjection, GlassError> {
    let airport = view
        .cache
        .detail(&point.ident)
        .map(|detail| &detail.airport)
        .filter(|_| point.kind == PointKind::Airport);
    let (facts_at, rest) = area.split_top(46.0);
    let (rect, foot) = rest.split_bottom(40.0);
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect,
        range_nm,
        ahead: false,
    };
    let centre = view.state.map.centre.unwrap_or(point.at);
    let up = chart_frame::up(view.suite, &view.state.map, framing);
    let map = chart_frame::looking_at(centre, up, framing);
    p.map(chart_frame::ground(view, "page", map));
    map::under(p, view, &map)?;
    map::over(p, view, &map)?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            let at = map.project(point.at.lat_deg, point.at.lon_deg);
            // The map may leave it out, or draw an airport over a station that stands there.
            let ground = Shows::on(view, &map).ground();
            symbols::known(ui.canvas, view.db, (at, 11.0), point, ground);
            ui.canvas.ring(at, 15.0, 2.0, Theme::WHITE);
            chart_frame::chrome(ui, view, &map);
            features::draw(ui, view, &map);
        });
        facts::draw(ui, view, facts_at, (point, airport));
        ui.canvas.fill(foot, Theme::PANEL);
        position(ui, view, foot.inset(4.0), point);
    })?;
    Ok(map)
}

fn position(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, foot: Rect, point: &NavPoint) {
    if let Some(fix) = view.suite.sensed.gps {
        let text = format!(
            "Brg {}   Dist {}NM",
            magnetic(view.suite, fix.at.course_deg(point.at)),
            distance(fix.at.distance_nm(point.at))
        );
        let at = pt(foot.x + 4.0, foot.centre().y);
        ui.canvas.text(at, bold(12.0, Theme::WHITE).left(), &text);
    }
    let [north, east] = written(point.at, view.suite.settings.position);
    for (index, line) in (0_u8..).zip([north, east]) {
        let at = pt(foot.right() - 4.0, foot.y + 8.0 + f32::from(index) * 16.0);
        ui.canvas.text(at, plain(11.0, Theme::WHITE).right(), &line);
    }
}

/// Which radio a frequency goes to.
pub(crate) fn radios(name: &str, khz: u32) -> Act {
    Act::Open(choose_radio(name, khz))
}

/// The airport's procedures.
fn procedures(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: &NavPoint) {
    let detail = view.cache.detail(&point.ident);
    let heads = detail.map_or(&[][..], |detail| &detail.procedures);
    if heads.is_empty() {
        forms::nothing(ui, area, "No Procedures");
        return;
    }
    let place = (ListId::Page, area.inset(4.0), 44.0);
    forms::list(ui, view.state, place, heads.len(), |ui, index, cell| {
        let Some(head) = heads.get(index) else { return };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let y = cell.centre().y;
        ui.canvas.text_within(
            pt(cell.x + 10.0, y),
            bold(12.5, Theme::WHITE).left(),
            cell.w - 80.0,
            &head.title,
        );
        let kind = match head.kind {
            ProcedureKind::Departure => "SID",
            ProcedureKind::Arrival => "STAR",
            ProcedureKind::Approach => "APPR",
        };
        let at = pt(cell.right() - 10.0, y);
        ui.canvas.text(at, plain(11.0, Theme::LABEL).right(), kind);
        ui.hit(
            cell,
            Act::Open(Popup::Procedure {
                airport: point.ident.clone(),
                key: head.key.clone(),
            }),
        );
    });
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let Some(point) = view.state.subject(view.suite) else {
        return Vec::new();
    };
    let take = |what| Act::Take(what, Box::new(point.clone()));
    let end = view.suite.fms.plan.points.len();
    let mut rows = vec![
        Row::Button("Direct-To".to_owned(), take(PointFor::Direct)),
        Row::Button("Add to Flight Plan".to_owned(), take(PointFor::Insert(end))),
    ];
    if is_stored(view, point) {
        rows.push(Row::Button(
            "Edit Waypoint".to_owned(),
            Act::Instead(editing(point)),
        ));
        rows.push(Row::Button(
            "Delete Waypoint".to_owned(),
            Act::Instead(deleting(point)),
        ));
    } else {
        rows.push(Row::Button(
            "Show on Map".to_owned(),
            Act::All(vec![
                Act::Show(super::super::act::Page::Map),
                Act::Map(MapAct::Go(point.at)),
            ]),
        ));
    }
    rows
}
