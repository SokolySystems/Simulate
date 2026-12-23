//! The waypoints the pilot stored.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind, UserSymbol};
use sim3x_avionics::suite::fms::{Fms, MAX_USER, PlanCommand, UserCommand};

use super::super::View;
use super::super::act::{Act, Entry, ListId, PlaceFor, PointFor, PointWindow, Popup, TextFor};
use super::super::fields::magnetic;
use super::super::forms::{self, Row, Tile};
use super::super::position;
use super::super::style::{bold, distance, plain};
use super::super::user_symbols;
use super::find;

fn send(command: UserCommand) -> Act {
    Act::Send(Command::Plan(PlanCommand::User(command)))
}

/// A waypoint at a place under the next free name.
pub(crate) fn new_user_point(fms: &Fms, at: LatLon, db: &dyn NavDb) -> NavPoint {
    let mut point = NavPoint::new(fms.free_name(), PointKind::User, at);
    point.elevation_ft = db.terrain_ft(at);
    point
}

/// Stores a waypoint at a place under the next free name, and does with it what `then` says.
pub(crate) fn storing(
    fms: &Fms,
    at: LatLon,
    db: &dyn NavDb,
    then: impl FnOnce(&NavPoint) -> Act,
) -> Act {
    let point = new_user_point(fms, at, db);
    let next = then(&point);
    let store = send(UserCommand::Store(Box::new(point)));
    // With the memory full there is no waypoint to go on with: the avionics say why.
    if fms.user_points.len() >= MAX_USER {
        return store;
    }
    Act::All(vec![store, next])
}

/// Stores a waypoint at a place and opens its window.
pub(crate) fn mark_here(view: &View<'_>, at: LatLon) -> Act {
    storing(&view.suite.fms, at, view.db, |point| {
        Act::Open(editing(point))
    })
}

/// The window that changes a stored waypoint.
pub(crate) fn editing(point: &NavPoint) -> Popup {
    Popup::Point(PointWindow::User(point.ident.clone()))
}

/// Asks whether to delete a stored waypoint.
pub(crate) fn deleting(point: &NavPoint) -> Popup {
    let ident = point.ident.clone();
    Popup::asking(format!("Delete {ident}?"), send(UserCommand::Delete(ident)))
}

/// Whether `point` is one of the stored waypoints.
pub(crate) fn is_stored(view: &View<'_>, point: &NavPoint) -> bool {
    point.kind == PointKind::User && stored(view, &point.ident).is_some()
}

fn stored<'a>(view: &View<'a>, ident: &str) -> Option<&'a NavPoint> {
    let points = &view.suite.fms.user_points;
    points.iter().find(|point| point.ident == ident)
}

/// The list.
pub(super) fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let points = &view.suite.fms.user_points;
    if points.is_empty() {
        forms::nothing(ui, area, "No User Waypoints");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        let Some(point) = points.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        find::row(ui, view, cell, point);
        let look = |what| Act::Take(what, Box::new(point.clone()));
        let options = vec![
            ("Direct-To".to_owned(), look(PointFor::Direct)),
            ("Show".to_owned(), look(PointFor::Look)),
            ("Edit Waypoint".to_owned(), Act::Instead(editing(point))),
            ("Delete Waypoint".to_owned(), Act::Instead(deleting(point))),
        ];
        ui.hit(cell, super::options::chooser(&point.ident, options));
    });
}

/// One waypoint: its symbol, its name, its altitude and where it is. A change is stored as
/// it is entered.
pub(super) fn window(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, ident: &str) {
    let inside = ui.window(window, "User Waypoint", Some(Act::Nothing));
    let Some(point) = stored(view, ident) else {
        return;
    };
    let (head, body) = inside.split_top(72.0);
    let (symbol, name) = head.split_left(72.0);
    let symbol = Rect::new(symbol.x, symbol.y, 66.0, 62.0);
    ui.button_body(symbol, ButtonLook::default());
    user_symbols::draw(ui.canvas, symbol.centre(), 15.0, point.symbol);
    let symbols = PointWindow::Symbols(ident.to_owned());
    ui.hit(symbol, Act::Open(Popup::Point(symbols)));
    let name = Rect::new(name.x, name.y, name.w, 62.0);
    let rename = Act::Enter(Entry::Text(TextFor::UserName(ident.into())));
    let look = ButtonLook::default().sized(14.0);
    ui.setting(name, "Name", ident, look, rename);
    let altitude = point
        .elevation_ft
        .map_or_else(|| "____ FT".to_owned(), |ft| format!("{ft:.0} FT"));
    let place = Entry::Place(PlaceFor::User(ident.into()));
    let written = position::written(point.at, view.suite.settings.position);
    let rows = [
        Row::typed("Altitude", altitude, Entry::UserAltitude(ident.into())),
        Row::typed("Location", written.join("  "), place),
    ];
    let (rows_at, rest) = body.split_top(2.0 * forms::ROW + 6.0);
    forms::form(ui, view.state, ListId::Popup, rows_at, &rows);
    if let Some(fix) = view.suite.sensed.gps {
        let course = magnetic(view.suite, fix.at.course_deg(point.at));
        let nm = distance(fix.at.distance_nm(point.at));
        let text = format!("Brg {course}   Dist {nm}NM");
        let at = pt(rest.x + 10.0, rest.y + 14.0);
        ui.canvas.text(at, plain(12.5, Theme::WHITE).left(), &text);
    }
    let foot = vec![Tile::new("Delete\nWaypoint", Act::Instead(deleting(point)))];
    super::footer(ui, rest, foot);
}

/// The symbols a waypoint can have.
pub(super) fn symbols(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, ident: &str) {
    let inside = ui.window(window, "Symbol", Some(Act::Nothing));
    let Some(point) = stored(view, ident) else {
        return;
    };
    for (index, symbol) in UserSymbol::ALL.into_iter().enumerate() {
        let cell = inside.cell([3, 3], [index % 3, index / 3], forms::GAP);
        let look = ButtonLook::default().selected(symbol == point.symbol);
        ui.button_body(cell, look);
        let middle = cell.centre();
        user_symbols::draw(ui.canvas, pt(middle.x, middle.y - 12.0), 15.0, symbol);
        let under = pt(middle.x, cell.bottom() - 16.0);
        ui.canvas
            .text(under, bold(12.0, Theme::WHITE), symbol.name());
        let changed = NavPoint {
            symbol,
            ..point.clone()
        };
        let change = UserCommand::Change(ident.to_owned(), Box::new(changed));
        ui.hit(cell, Act::All(vec![send(change), Act::Close]));
    }
}
