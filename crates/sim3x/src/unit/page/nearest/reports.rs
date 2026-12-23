//! The weather reports nearest the aircraft.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::navdata::Airport;
use sim3x_avionics::sensed::Metar;

use super::super::super::View;
use super::super::super::act::{Act, ListId, PointFor, Tabs};
use super::super::super::cache::NEAREST_NM;
use super::super::super::fields;
use super::super::super::forms;
use super::super::super::style::{bold, plain};
use super::super::{layers, waypoint};
use super::figures;

/// Height of a report.
const ROW_H: f32 = 92.0;
/// Width of the button with the frequency of the field's own broadcast.
const TUNED_W: f32 = 104.0;

/// The list: the station, where it is, what it says, and where it can be heard.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (Some(weather), Some(fix)) = (&view.suite.sensed.weather, view.suite.sensed.gps) else {
        forms::nothing(ui, area, "No Weather Data");
        return;
    };
    let mut reports: Vec<_> = weather
        .metars
        .iter()
        .map(|metar| (metar, fix.at.distance_nm(metar.at)))
        .filter(|(_, nm)| *nm <= NEAREST_NM)
        .collect();
    reports.sort_by(|a, b| a.1.total_cmp(&b.1));
    if reports.is_empty() {
        forms::nothing(ui, area, "None Within 200 NM");
        return;
    }
    let place = (ListId::Page, area, ROW_H);
    forms::list(ui, view.state, place, reports.len(), |ui, index, cell| {
        if let Some((metar, _)) = reports.get(index) {
            row(ui, view, cell.inset(2.0), metar);
        }
    });
}

fn row(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, cell: Rect, metar: &Metar) {
    let airport = view.db.airport(&metar.ident);
    let heard = airport.as_ref().and_then(broadcast);
    let (told, tuned) = match heard {
        Some(_) => cell.split_left(cell.w - TUNED_W),
        None => (cell, Rect::default()),
    };
    ui.button_body(told, ButtonLook::default());
    let (head, text) = told.split_top(32.0);
    let flag = pt(head.x + 29.0, head.y + 11.0);
    layers::flag(ui.canvas, flag, layers::conditions(metar));
    ui.canvas.text(
        pt(head.x + 36.0, head.centre().y),
        bold(14.0, Theme::CYAN).left(),
        &metar.ident,
    );
    figures(ui, view, head, metar.at, [0.62, 0.95, 0.0]);
    let style = plain(11.0, Theme::WHITE);
    let lines = forms::wrapped(ui, style, text.w - 20.0, &metar.text);
    for (line, y) in lines.iter().take(3).zip([8.0, 25.0, 42.0]) {
        ui.canvas
            .text(pt(text.x + 10.0, text.y + y), style.left(), line);
    }
    let Some(airport) = airport else { return };
    if let Some((service, khz)) = heard {
        let place = Rect::new(tuned.x + 4.0, tuned.y, tuned.w - 4.0, tuned.h);
        let (written, _) = fields::frequency(khz);
        let name = format!("{} {service}", metar.ident);
        let look = ButtonLook::default().sized(13.0);
        ui.setting(place, service, &written, look, waypoint::radios(&name, khz));
    }
    let look = Act::Take(PointFor::Look, Box::new(airport.point));
    ui.hit(told, Act::All(vec![Act::Tab(Tabs::Waypoint, 3), look]));
}

/// What a field says of its own weather by radio.
fn broadcast(airport: &Airport) -> Option<(&'static str, u32)> {
    ["ATIS", "AWOS", "ASOS"].into_iter().find_map(|service| {
        let mut offered = airport.frequencies.iter();
        let found = offered.find(|frequency| frequency.service == service)?;
        Some((service, found.khz))
    })
}
