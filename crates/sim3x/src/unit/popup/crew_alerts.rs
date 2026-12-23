//! Every crew alert, when there are more than fit beside the compass.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::suite::alerts::AlertLevel;

use super::super::View;
use super::super::act::{Act, ListId};
use super::super::forms;
use super::super::style::{bold, plain};

/// Draws the alerts, the most urgent first.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let alerts = &view.suite.alerts.crew;
    if alerts.is_empty() {
        forms::nothing(ui, area, "No CAS Messages");
        return;
    }
    let place = (ListId::Popup, area, 40.0);
    forms::list(ui, view.state, place, alerts.len(), |ui, index, cell| {
        let Some(alert) = alerts.get(index) else {
            return;
        };
        let (colour, level) = match alert.level {
            AlertLevel::Warning => (Theme::RED, "WARNING"),
            AlertLevel::Caution => (Theme::YELLOW, "CAUTION"),
            AlertLevel::Advisory => (Theme::WHITE, "ADVISORY"),
        };
        let y = cell.centre().y;
        let style = bold(14.0, colour).left();
        ui.canvas.text(pt(cell.x + 12.0, y), style, &alert.text);
        let style = plain(11.0, Theme::LABEL).right();
        ui.canvas.text(pt(cell.right() - 12.0, y), style, level);
        let foot = [
            pt(cell.x, cell.bottom() - 1.0),
            pt(cell.right(), cell.bottom() - 1.0),
        ];
        ui.canvas.path(&foot, 1.0, Theme::RULE);
    });
}
