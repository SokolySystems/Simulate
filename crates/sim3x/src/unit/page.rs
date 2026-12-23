//! The pages of the multi-function side.

mod alerting;
mod chart_frame;
mod charts;
mod checklists;
mod engine;
mod features;
mod info;
pub(super) mod layers;
mod map;
mod map_setup;
mod nearest;
mod picking;
mod plan;
mod runways;
mod terrain;
mod traffic;
mod warning;
mod waypoint;
mod weather;

use sim_glass::{GlassError, MapProjection, Rect, Rgba8, Theme, pt};

use super::View;
use super::act::{Act, Page, Popup};
use super::forms::Row;
use super::painter::Painter;
use super::state::page_names;
use super::style::{BAR, bold};
use super::symbols;

pub(crate) use alerting::sensitivity;
pub(crate) use chart_frame::{
    Framing, frame, ground, looking_at, night, scale, scale_nm, zoom_buttons,
};
pub(crate) use engine::cylinders;
pub(crate) use features::{pointed, waypoints_at};
#[cfg(test)]
pub(crate) use layers::Bands;
pub(crate) use layers::Shading;
pub(crate) use layers::flown;
pub(crate) use map::{more as more_of_map, small as small_map};
pub(crate) use map_setup::{map_setup, menu as map_setup_menu};
pub(crate) use nearest::airspaces::{
    class as airspace_class, limits as airspace_limits, standing_of as airspace_standing,
    status as airspace_status,
};
pub(crate) use nearest::figures;
pub(crate) use picking::picked;
pub(crate) use plan::{Listed, of_approach, plan_list, source as plan_source};
pub(crate) use traffic::Scope;
pub(crate) use warning::draw as warn;
pub(crate) use waypoint::frequency_list;
pub(crate) use weather::{
    data_link, data_link_menu, legend as weather_legend, products as weather_products,
    stations as ground_stations,
};

/// Height of the bar that names the pages.
pub(crate) const BAR_H: f32 = 34.0;

/// Draws the page and the bar beneath it. Returns the projection of the map that can be
/// dragged, if the page has one.
pub(crate) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let (body, bar) = area.split_bottom(BAR_H);
    let map = match view.state.page {
        Page::Map => match &view.state.draft {
            Some(draft) => plan::on_map::draw(p, view, body, draft)?,
            None => map::draw(p, view, body)?,
        },
        Page::Charts => charts::draw(p, view, body)?,
        Page::Waypoint => waypoint::draw(p, view, body)?,
        Page::Plan => plan::draw(p, view, body)?,
        Page::Weather => weather::draw(p, view, body)?,
        Page::Terrain => terrain::draw(p, view, body)?,
        page => {
            p.scene(|ui| {
                ui.canvas.fill(body, Theme::PANEL);
                match page {
                    Page::Traffic => traffic::draw(ui, view, body),
                    Page::Info => info::draw(ui, view, body),
                    Page::Engine => engine::draw(ui, view, body),
                    Page::Nearest(nearest) => nearest::draw(ui, view, body, nearest),
                    _ => checklists::draw(ui, view, body),
                }
            })?;
            None
        }
    };
    p.scene(|ui| page_bar(ui, view, bar))?;
    Ok(map)
}

/// The page's own menu.
pub(crate) fn menu(view: &View<'_>) -> Vec<Row> {
    match view.state.page {
        Page::Map => map::menu(view),
        Page::Charts => charts::menu(view),
        Page::Waypoint => waypoint::menu(view),
        Page::Plan => plan::menu(view),
        Page::Weather => weather::menu(view),
        Page::Terrain => terrain::menu(view),
        Page::Traffic => traffic::menu(view),
        Page::Info => info::menu(view),
        Page::Engine => engine::menu(view),
        Page::Checklists => checklists::menu(),
        Page::Nearest(nearest) => nearest::menu(view, nearest),
    }
}

/// The page's name, and the names of the others with the present one lit.
fn page_bar(ui: &mut sim_glass::Ui<'_, '_, Act>, view: &View<'_>, bar: Rect) {
    ui.canvas.shade(bar, Rgba8::rgb(58, 63, 68), BAR);
    ui.canvas
        .line(pt(bar.x, bar.y), pt(bar.right(), bar.y), 1.5, Theme::EDGE);
    let now = view.state.page;
    let [name, _] = page_names(now);
    let y = bar.centre().y;
    symbols::page(ui.canvas, pt(bar.x + 22.0, y), 10.0, now);
    ui.canvas
        .text(pt(bar.x + 42.0, y), bold(15.0, Theme::WHITE).left(), name);
    ui.hit(bar, Act::Open(Popup::SelectPage));
    let pages = view.state.pages(view.suite);
    let style = bold(11.0, Theme::WHITE);
    let widths: Vec<f32> = pages
        .iter()
        .map(|page| ui.canvas.width(style, page_names(*page)[1]) + 11.0)
        .collect();
    let named = ui.canvas.width(bold(15.0, Theme::WHITE), name) + 56.0;
    let room = bar.w - named - 24.0;
    let at = pages.iter().position(|page| *page == now).unwrap_or(0);
    let first = first_shown(&widths, at, room);
    let shown: Vec<(usize, f32)> = widths
        .iter()
        .copied()
        .enumerate()
        .skip(first)
        .scan(0.0, |sum, (index, wide)| {
            *sum += wide;
            (*sum <= room).then_some((index, wide))
        })
        .collect();
    let total: f32 = shown.iter().map(|(_, wide)| wide).sum();
    let mut x = bar.right() - 14.0 - total;
    if first > 0 {
        more(ui, pt(x - 5.0, y), -1.0);
    }
    if first + shown.len() < pages.len() {
        more(ui, pt(bar.right() - 7.0, y), 1.0);
    }
    for (index, wide) in shown {
        let Some(page) = pages.get(index) else { break };
        let cell = Rect::new(x, bar.y + 4.0, wide, bar.h - 8.0);
        if *page == now {
            ui.canvas.fill(cell, Rgba8::rgb(20, 130, 176));
            ui.canvas.frame(cell, 1.5, Theme::CYAN);
        }
        ui.canvas.text(cell.centre(), style, page_names(*page)[1]);
        x += wide;
    }
}

/// The first name shown so that the present one has its neighbours in sight.
fn first_shown(widths: &[f32], at: usize, room: f32) -> usize {
    let fits = |first: &usize| {
        let through: f32 = widths.iter().skip(*first).take(at + 2 - first).sum();
        through <= room
    };
    (0..=at).find(fits).unwrap_or(at)
}

/// The arrow that says there are more pages on that side.
fn more(ui: &mut sim_glass::Ui<'_, '_, Act>, at: sim_glass::Point, side: f32) {
    let shape = [
        pt(at.x + side * 4.0, at.y),
        pt(at.x - side * 3.0, at.y - 6.0),
        pt(at.x - side * 3.0, at.y + 6.0),
    ];
    ui.canvas.polygon(&shape, Theme::CYAN);
}
