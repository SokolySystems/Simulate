//! The window that comes up over a page when terrain or traffic threatens.

use sim_glass::{Rect, Theme, Ui};

use super::super::View;
use super::super::act::{Act, Page};
use super::super::style::bold;
use super::chart_frame::{self, Framing};
use super::{layers, terrain, traffic};

/// Edge of the window.
const SIDE: f32 = 172.0;
/// Range of the outer ring of the traffic, nautical miles.
const TRAFFIC_NM: f64 = 4.0;
/// What half of the terrain window spans.
const TERRAIN_NM: f64 = 3.0;

/// Draws the window when there is an alert the page itself does not show.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, body: Rect) {
    if view.state.hushed {
        return;
    }
    let hazards = &view.suite.hazards;
    let page = view.state.page;
    let window = Rect::new(body.x + 4.0, body.bottom() - SIDE - 4.0, SIDE, SIDE);
    let (title, colour) = match (hazards.terrain, hazards.traffic_alert()) {
        (Some(alert), _) if page != Page::Terrain => {
            let warning = alert.level == crate::suite::alerts::AlertLevel::Warning;
            let colour = if warning { Theme::RED } else { Theme::YELLOW };
            ("Terrain", colour)
        }
        (_, Some(_)) if page != Page::Traffic => ("Traffic", Theme::YELLOW),
        _ => return,
    };
    ui.canvas.fill(window, Theme::BLACK);
    let (head, inside) = window.split_top(22.0);
    ui.canvas.fill(head, Theme::WINDOW);
    ui.canvas
        .text(head.centre(), bold(11.5, Theme::WHITE), title);
    ui.clip(inside, |ui| {
        if title == "Terrain" {
            ground(ui, view, inside);
        } else {
            let radius = inside.h / 2.0 - 8.0;
            traffic::scope(ui, view.suite, (inside.centre(), radius), TRAFFIC_NM);
        }
    });
    ui.canvas.frame(window, 2.5, colour);
    ui.hit(window, Act::Hush);
}

fn ground(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, inside: Rect) {
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    let framing = Framing {
        rect: inside,
        range_nm: TERRAIN_NM,
        ahead: false,
    };
    let map = chart_frame::looking_at(fix.at, fix.track_deg, framing);
    layers::relief(ui.canvas, view.suite, &map, &view.cache.relief);
    if let Some(at) = view.suite.hazards.terrain.and_then(|alert| alert.at) {
        let place = map.project(at.lat_deg, at.lon_deg);
        terrain::cross(ui, place, 7.0);
    }
    layers::ownship(ui.canvas, view.suite, &map);
}
