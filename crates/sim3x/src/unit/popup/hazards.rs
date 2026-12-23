//! The windows about the hazards.

use sim_glass::{Rect, Theme, Ui, pt};

use super::super::View;
use super::super::act::{Act, HazardWindow, ListId};
use super::super::forms;
use super::super::page;
use super::super::style::plain;

/// Size of the window, pixels.
pub(super) const fn size(window: &HazardWindow) -> [f32; 2] {
    match window {
        HazardWindow::Sensitivity => [440.0, 210.0],
        HazardWindow::Legend => [440.0, 390.0],
        HazardWindow::WeatherInfo | HazardWindow::DataLink => [500.0, 620.0],
        HazardWindow::Stations => [500.0, 400.0],
        HazardWindow::DataLinkMenu | HazardWindow::SetupMenu => [380.0, 130.0],
        HazardWindow::MapMore => [380.0, 180.0],
        HazardWindow::Told { .. } => [460.0, 360.0],
    }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, about: &HazardWindow) {
    let (title, rows) = match about {
        HazardWindow::Sensitivity => return page::sensitivity(ui, view, window),
        HazardWindow::Legend => {
            let inside = ui.window(window, "Weather Legend", Some(Act::Nothing));
            return page::weather_legend(ui, view, inside);
        }
        HazardWindow::Told { title, text } => return told(ui, window, title, text),
        HazardWindow::WeatherInfo => ("Weather Information", page::weather_products(view)),
        HazardWindow::DataLink => ("Data Link", page::data_link(view)),
        HazardWindow::DataLinkMenu => ("Data Link Options", page::data_link_menu()),
        HazardWindow::Stations => ("Ground Stations", page::ground_stations(view)),
        HazardWindow::MapMore => ("More Map Options", page::more_of_map()),
        HazardWindow::SetupMenu => ("Map Setup Options", page::map_setup_menu(view)),
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    if rows.is_empty() {
        // Something may be heard without the receiver telling from where.
        let hears = view.suite.sensed.data_link.uplink;
        let said = if hears {
            "Not Identified"
        } else {
            "None Received"
        };
        forms::nothing(ui, inside, said);
        return;
    }
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

fn told(ui: &mut Ui<'_, '_, Act>, window: Rect, title: &str, text: &str) {
    let inside = ui.window(window, title, Some(Act::Nothing)).inset(10.0);
    let style = plain(14.0, Theme::WHITE);
    let lines = forms::wrapped(ui, style, inside.w, text);
    for (index, line) in lines.iter().enumerate() {
        let y = inside.y + 14.0 + index as f32 * 22.0;
        if y < inside.bottom() {
            ui.canvas.text(pt(inside.x, y), style.left(), line);
        }
    }
}
