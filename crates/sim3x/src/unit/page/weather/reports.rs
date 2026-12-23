//! The reports and the notices of airports in words.

use sim_glass::{Rect, Theme, Ui, pt};

use super::super::super::View;
use super::super::super::act::Act;
use super::super::super::forms;
use super::super::super::style::{bold, plain};
use super::super::layers;
use super::sky::written;

/// Writes `text` from `y` on, and gives where the next begins, unless it is full.
fn paragraph(ui: &mut Ui<'_, '_, Act>, inside: Rect, y: f32, text: &str) -> Option<f32> {
    let style = plain(13.0, Theme::WHITE);
    let mut y = y;
    for line in forms::wrapped(ui, style, inside.w, text) {
        if y > inside.bottom() {
            return None;
        }
        ui.canvas.text(pt(inside.x, y), style.left(), &line);
        y += 20.0;
    }
    Some(y + 12.0)
}

/// An airport's report and forecast, on its waypoint page.
pub(crate) fn report(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, ident: &str) {
    let weather = view.suite.sensed.weather.as_ref();
    let metar = weather.and_then(|w| w.metars.iter().find(|m| m.ident == ident));
    let forecast = weather.and_then(|w| w.forecasts.iter().find(|f| f.ident == ident));
    if metar.is_none() && forecast.is_none() {
        forms::nothing(ui, area, "No Weather Available");
        return;
    }
    let inside = area.inset(12.0);
    let mut y = inside.y + 12.0;
    if let Some(metar) = metar {
        let flag = pt(inside.right() - 4.0, y - 5.0);
        layers::flag(ui.canvas, flag, layers::conditions(metar));
    }
    let parts = [
        ("METAR", metar.map(|m| (&m.text, m.age_min))),
        ("TAF", forecast.map(|f| (&f.text, f.age_min))),
    ];
    for (title, part) in parts {
        let title = format!("{title}  {}", written(part.map(|(_, age_min)| age_min)));
        ui.canvas
            .text(pt(inside.x, y), bold(13.0, Theme::CYAN).left(), &title);
        let text = part.map_or("Not available", |(text, _)| text.as_str());
        let Some(next) = paragraph(ui, inside, y + 24.0, text) else {
            return;
        };
        y = next;
    }
}

/// An airport's notices, on its waypoint page.
pub(crate) fn notices(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, ident: &str) {
    let weather = view.suite.sensed.weather.as_ref();
    let notices = weather.iter().flat_map(|weather| &weather.notams);
    let mut notices = notices.filter(|notam| notam.ident == ident).peekable();
    let Some(first) = notices.peek() else {
        forms::nothing(ui, area, "No NOTAMs Available");
        return;
    };
    let inside = area.inset(12.0);
    let title = format!("NOTAM  {}", written(Some(first.age_min)));
    let y = inside.y + 12.0;
    ui.canvas
        .text(pt(inside.x, y), bold(13.0, Theme::CYAN).left(), &title);
    let mut y = y + 24.0;
    for notam in notices {
        let Some(next) = paragraph(ui, inside, y, &notam.text) else {
            return;
        };
        y = next;
    }
}
