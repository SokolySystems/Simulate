//! Windows about a waypoint, or something else the database knows.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::navdata::Airspace;

use super::super::View;
use super::super::act::{Act, ListId, PointWindow, Popup};
use super::super::fields::enroute;
use super::super::forms::{self, Row};
use super::super::page::{
    airspace_class, airspace_limits, airspace_standing, airspace_status, frequency_list,
};
use super::super::style::plain;
use super::{find, user_points};

/// Draws one.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, what: &PointWindow) {
    match what {
        PointWindow::Found(found) => find::found(ui, view, window, found),
        PointWindow::Airspace(space) => airspace(ui, view, window, space),
        PointWindow::Frequency(title, lines) => told(ui, window, title, lines),
        PointWindow::Controllers(space) => controllers(ui, view, window, space),
        PointWindow::User(ident) => user_points::window(ui, view, window, ident),
        PointWindow::Symbols(ident) => user_points::symbols(ui, view, window, ident),
    }
}

/// Everything known of an airspace, and how it stands to the aircraft now.
fn airspace(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, space: &Airspace) {
    let inside = ui.window(window, &space.name, Some(Act::Nothing));
    let fact = |name: &str, value: &str| Row::Fact(name.to_owned(), value.to_owned());
    let standing = airspace_standing(view, space);
    let status = standing.map_or("____", |standing| airspace_status(standing).0);
    let entry = standing.and_then(|standing| standing.entry_s);
    let rows = [
        fact("Class", airspace_class(space)),
        fact(
            "Controlling Agency",
            space.agency.as_deref().unwrap_or("____"),
        ),
        fact("Vertical Limits", &airspace_limits(space)),
        fact("Status", status),
        fact(
            "Time to Entry",
            &entry.map_or_else(|| "__:__".to_owned(), enroute),
        ),
        Row::Button(
            "Frequencies".to_owned(),
            Act::Open(Popup::Point(PointWindow::Controllers(Box::new(
                space.clone(),
            )))),
        ),
    ];
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

/// The frequencies of whoever controls an airspace. Pressing one offers it to a radio.
fn controllers(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, space: &Airspace) {
    let inside = ui.window(window, &space.name, Some(Act::Nothing));
    let tuned = view.db.airspace_frequencies(space);
    frequency_list(ui, view, (ListId::Popup, inside), "", &tuned);
}

/// A title and lines beneath it.
fn told(ui: &mut Ui<'_, '_, Act>, window: Rect, title: &str, lines: &[String]) {
    let inside = ui.window(window, title, Some(Act::Nothing));
    let style = plain(13.0, Theme::WHITE).left();
    let mut y = inside.y + 14.0;
    for line in lines {
        for part in forms::wrapped(ui, style, inside.w - 20.0, line) {
            if y > inside.bottom() - 8.0 {
                return;
            }
            ui.canvas.text(pt(inside.x + 10.0, y), style, &part);
            y += 20.0;
        }
        y += 6.0;
    }
}
