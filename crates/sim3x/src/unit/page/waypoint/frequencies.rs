//! The frequencies of an airport or an airspace.

use sim_glass::{ButtonLook, Rect, Ui};

use sim3x_avionics::navdata::{AirportFrequency, NavPoint};

use super::super::super::View;
use super::super::super::act::{Act, ListId, PointWindow, Popup};
use super::super::super::forms;
use super::super::super::popup::frequency;

/// The name of a service and how much of it there is: `RX` when it can only be received,
/// `PT` when it is not always there, a star when more is known of it.
fn name(service: &AirportFrequency) -> String {
    let marks = [
        (service.receive_only, "RX"),
        (service.part_time, "PT"),
        (!service.notes.is_empty(), "*"),
    ];
    let mut name = service.service.clone();
    for (_, mark) in marks.into_iter().filter(|(applies, _)| *applies) {
        name.push_str("  ");
        name.push_str(mark);
    }
    name
}

/// The tab; pressing a frequency offers it to a radio, and the button beside it tells what
/// else is known of it.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: &NavPoint) {
    let detail = view.cache.detail(&point.ident);
    let rows = detail.map_or(&[][..], |detail| &detail.airport.frequencies);
    list(ui, view, (ListId::Page, area), &point.ident, rows);
}

/// The services of one place, called by its name.
pub(crate) fn list(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    (id, area): (ListId, Rect),
    of: &str,
    rows: &[AirportFrequency],
) {
    if rows.is_empty() {
        forms::nothing(ui, area, "No Frequencies");
        return;
    }
    let place = (id, area.inset(4.0), 46.0);
    forms::list(ui, view.state, place, rows.len(), |ui, index, cell| {
        let Some(row) = rows.get(index) else { return };
        let cell = cell.inset(2.0);
        let (tuned, about) = if row.notes.is_empty() {
            (cell, None)
        } else {
            let (tuned, about) = cell.split_left(cell.w - 46.0);
            (tuned, Some(about))
        };
        let called = format!("{of} {}", row.service);
        let called = called.trim_start();
        let act = super::radios(called, row.khz);
        frequency(ui, tuned, &name(row), row.khz, act);
        if let Some(about) = about {
            let button = Rect::new(about.x + 4.0, about.y, about.w - 4.0, about.h);
            let title = format!("{called}  {:.3}", f64::from(row.khz) / 1_000.0);
            let window = PointWindow::Frequency(title, row.notes.clone());
            let look = ButtonLook::default().sized(15.0);
            ui.button(button, "i", look, Act::Open(Popup::Point(window)));
        }
    });
}
