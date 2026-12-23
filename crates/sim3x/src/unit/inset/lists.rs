//! The small windows that are lists: a finger scrolls them, and a touch opens what it is on.

use sim_glass::{Align, Rect, Theme, Ui, pt};

use sim3x_avionics::navdata::NavPoint;

use super::super::View;
use super::super::act::{Act, ListId, Page, PointFor};
use super::super::fields::enroute;
use super::super::forms;
use super::super::page;
use super::super::style::{bold, distance};

/// The points ahead in the plan: identifier, distance and time. A touch opens the plan.
pub(super) fn plan(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, id: ListId, area: Rect) {
    let suite = view.suite;
    let speed = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
    let points = suite.fms.ahead();
    let direct = suite.fms.leg.iter().map(|leg| &leg.to);
    let direct = direct.filter(|_| points.is_empty());
    let shown: Vec<&NavPoint> = points.iter().chain(direct).map(|p| &p.point).collect();
    if shown.is_empty() {
        forms::nothing(ui, area, "No Flight Plan");
        return;
    }
    let mut sums = suite.fms.cumulative(speed);
    if let (true, Some(guidance)) = (sums.is_empty(), suite.fms.guidance) {
        sums.push((guidance.distance_nm, guidance.ete_s));
    }
    let rows: Vec<_> = shown.into_iter().zip(sums).collect();
    let place = (id, area, 30.0);
    forms::list(ui, view.state, place, rows.len(), |ui, index, cell| {
        let Some((point, (nm, time))) = rows.get(index) else {
            return;
        };
        let colour = if index == 0 {
            Theme::MAGENTA
        } else {
            Theme::WHITE
        };
        let y = cell.centre().y;
        let style = bold(12.5, colour);
        ui.canvas
            .text(pt(cell.x + 8.0, y), style.left(), &point.ident);
        ui.canvas.runs(
            pt(cell.x + cell.w * 0.66, y),
            Align::Right,
            &[(style, &distance(*nm)), (style.sized(8.0), "NM")],
        );
        let time = time.map_or_else(|| "__:__".to_owned(), enroute);
        ui.canvas
            .text(pt(cell.right() - 8.0, y), style.right(), &time);
    });
    // Dragging finds the list beneath, a touch the plan.
    ui.hit(area, Act::Show(Page::Plan));
}

/// The nearest airports. A touch opens the one it is on.
pub(super) fn airports(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, id: ListId, area: Rect) {
    let airports = &view.cache.airports;
    if airports.is_empty() {
        forms::nothing(ui, area, "None Within 200 NM");
        return;
    }
    let place = (id, area, 40.0);
    forms::list(ui, view.state, place, airports.len(), |ui, index, cell| {
        let Some(airport) = airports.get(index) else {
            return;
        };
        let point = &airport.point;
        let y = cell.centre().y;
        ui.canvas.text(
            pt(cell.x + 8.0, y),
            bold(13.0, Theme::CYAN).left(),
            &point.ident,
        );
        page::figures(ui, view, cell, point.at, [0.52, 0.76, 1.0]);
        let feet = point
            .longest_runway_ft
            .map_or_else(String::new, |ft| format!("{ft:.0}"));
        ui.canvas.text(
            pt(cell.right() - 6.0, y),
            bold(11.0, Theme::WHITE).right(),
            &feet,
        );
        ui.hit(cell, Act::Take(PointFor::Look, Box::new(point.clone())));
    });
}
