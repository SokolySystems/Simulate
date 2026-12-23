//! The airspaces the aircraft is in, near or heading for.

use sim_glass::{ButtonLook, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::navdata::{Airspace, AirspaceClass};
use sim3x_avionics::suite::hazards::{Nearness, Standing, standing};

use super::super::super::View;
use super::super::super::act::{Act, ListId, PointWindow, Popup};
use super::super::super::fields::enroute;
use super::super::super::forms;
use super::super::super::style::{bold, plain};

/// What the class of an airspace is called.
pub(crate) const fn class(space: &Airspace) -> &'static str {
    match space.class {
        AirspaceClass::B => "Class B",
        AirspaceClass::C => "Class C",
        AirspaceClass::D => "Class D",
        AirspaceClass::Restricted => "Restricted",
        AirspaceClass::Prohibited => "Prohibited",
        AirspaceClass::Warning => "Warning",
        AirspaceClass::Alert => "Alert",
        AirspaceClass::Military => "MOA",
        AirspaceClass::Other => "Other",
        AirspaceClass::EuroAirway => "Airway",
    }
}

/// The floor and the ceiling, from the ground up where that is the floor.
pub(crate) fn limits(space: &Airspace) -> String {
    let floor = if space.floor_ft > 0.0 {
        format!("{:.0}FT", space.floor_ft)
    } else {
        "SFC".to_owned()
    };
    format!("{floor} - {:.0}FT", space.ceiling_ft)
}

/// How an airspace stands to the aircraft now.
pub(crate) fn standing_of(view: &View<'_>, space: &Airspace) -> Option<Standing> {
    let fix = view.suite.sensed.gps?;
    standing(space, &fix, fix.altitude_ft)
}

/// The words for it, and the colour they are in.
pub(crate) fn status(standing: Standing) -> (&'static str, Rgba8) {
    match standing.nearness {
        Nearness::Ahead => ("Ahead", Theme::WHITE),
        Nearness::Near => ("Near", Theme::WHITE),
        Nearness::NearAndAhead => ("Near & Ahead", Theme::YELLOW),
        Nearness::Inside => ("Inside", Theme::YELLOW),
    }
}

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let mut near: Vec<(&Airspace, Standing)> = view
        .cache
        .airspaces
        .iter()
        .filter_map(|space| Some((space, standing_of(view, space)?)))
        .collect();
    // What the aircraft is in comes first, then what it enters soonest, then what is near.
    let order = |standing: &Standing| match standing.nearness {
        Nearness::Inside => 0.0,
        _ => standing.entry_s.unwrap_or(f64::INFINITY),
    };
    near.sort_by(|a, b| order(&a.1).total_cmp(&order(&b.1)));
    if near.is_empty() {
        forms::nothing(ui, area, "No Immediate Airspace");
        return;
    }
    let place = (ListId::Page, area, 74.0);
    forms::list(ui, view.state, place, near.len(), |ui, index, cell| {
        if let Some((space, standing)) = near.get(index) {
            row(ui, cell.inset(2.0), space, *standing);
        }
    });
}

fn row(ui: &mut Ui<'_, '_, Act>, cell: Rect, space: &Airspace, standing: Standing) {
    ui.button_body(cell, ButtonLook::default());
    let left = cell.x + 12.0;
    let right = cell.right() - 12.0;
    let small = plain(11.0, Theme::WHITE);
    ui.canvas.text_within(
        pt(left, cell.y + 16.0),
        bold(13.0, Theme::CYAN).left(),
        cell.w - 160.0,
        &space.name,
    );
    let agency = space.agency.as_deref().unwrap_or("____");
    ui.canvas.text_within(
        pt(left, cell.y + 36.0),
        small.left(),
        cell.w - 160.0,
        agency,
    );
    let about = format!("{}   {}", class(space), limits(space));
    ui.canvas
        .text(pt(left, cell.y + 55.0), small.left(), &about);
    let (words, colour) = status(standing);
    ui.canvas
        .text(pt(right, cell.y + 24.0), bold(12.5, colour).right(), words);
    if let Some(seconds) = standing.entry_s {
        let at = pt(right, cell.y + 46.0);
        ui.canvas
            .text(at, bold(12.5, Theme::WHITE).right(), &enroute(seconds));
    }
    let window = PointWindow::Airspace(Box::new(space.clone()));
    ui.hit(cell, Act::Open(Popup::Point(window)));
}
