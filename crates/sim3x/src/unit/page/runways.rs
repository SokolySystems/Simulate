//! An airport's runways.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::earth::wrap_180;
use sim3x_avionics::navdata::{NavPoint, Runway};

use super::super::View;
use super::super::act::{Act, Tabs};
use super::super::forms;
use super::super::popup::chooser;
use super::super::style::{bold, plain};
use super::chart_frame::{self, Framing};
use super::layers;

/// The runway tab.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: &NavPoint) {
    let airport = view
        .cache
        .detail(&point.ident)
        .map(|detail| &detail.airport);
    let Some(airport) = airport.filter(|airport| !airport.runways.is_empty()) else {
        forms::nothing(ui, area, "No Runways");
        return;
    };
    let (picture, below) = area.split_top(area.h * 0.56);
    let feet = airport.point.longest_runway_ft.unwrap_or(3_000.0);
    let framing = Framing {
        rect: picture.inset(4.0),
        range_nm: (layers::miles(feet) * 0.72).max(0.2),
        ahead: false,
    };
    let map = chart_frame::looking_at(middle(airport), 0.0, framing);
    ui.canvas.fill(picture, Theme::BLACK);
    ui.clip(picture, |ui| layers::diagram(ui.canvas, airport, &map));
    let chosen = view.state.tab(Tabs::Runway).min(airport.runways.len() - 1);
    let Some(runway) = airport.runways.get(chosen) else {
        return;
    };
    let names = |runway: &Runway| {
        let [a, b] = &runway.ends;
        format!("{}-{}", a.ident, b.ident)
    };
    let options = airport
        .runways
        .iter()
        .enumerate()
        .map(|(index, runway)| {
            let act = Act::All(vec![Act::Close, Act::Tab(Tabs::Runway, index)]);
            (format!("Runway {}", names(runway)), act)
        })
        .collect();
    let button = Rect::new(below.x + 6.0, below.y + 8.0, below.w * 0.5, 44.0);
    ui.button(
        button,
        &format!("Runway {}", names(runway)),
        ButtonLook::default().sized(13.0),
        chooser("Runway", options),
    );
    facts(ui, view, below, point, runway);
}

fn middle(airport: &sim3x_avionics::navdata::Airport) -> sim3x_avionics::earth::LatLon {
    let ends = || airport.runways.iter().flat_map(|runway| &runway.ends);
    let count = ends().count().max(1) as f64;
    let mean = |get: fn(sim3x_avionics::earth::LatLon) -> f64| {
        ends().map(|end| get(end.threshold)).sum::<f64>() / count
    };
    sim3x_avionics::earth::LatLon::new(mean(|at| at.lat_deg), mean(|at| at.lon_deg))
}

fn facts(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    below: Rect,
    point: &NavPoint,
    runway: &Runway,
) {
    let lines = [
        format!("{:.0} x {:.0}ft", runway.length_ft, runway.width_ft),
        runway.surface.clone(),
        if runway.lighted {
            "Lighted".to_owned()
        } else {
            "No Lights".to_owned()
        },
    ];
    for (index, line) in (0_u8..).zip(lines) {
        let at = pt(below.x + 12.0, below.y + 74.0 + f32::from(index) * 24.0);
        ui.canvas.text(at, plain(13.0, Theme::WHITE).left(), &line);
    }
    let x = below.x + below.w * 0.55;
    ui.canvas.text(
        pt(x, below.y + 74.0),
        bold(12.0, Theme::LABEL).left(),
        "Wind",
    );
    let metars = view.suite.sensed.weather.as_ref().map(|w| &w.metars);
    let metar = metars.and_then(|metars| metars.iter().find(|m| m.ident == point.ident));
    for (index, end) in (0_u8..).zip(&runway.ends) {
        let blow = metar.and_then(|m| m.wind_deg.map(|from| (from, m.wind_kt)));
        let text = blow.map_or_else(
            || format!("{}: ---", end.ident),
            |(from, kt)| {
                let off = wrap_180(from - end.course_deg).to_radians();
                let (head, cross) = (kt * off.cos(), kt * off.sin());
                let along = if head < 0.0 { "tail" } else { "head" };
                let side = if cross < 0.0 { "left" } else { "right" };
                format!(
                    "{}: {:.0} {along} {:.0} {side}",
                    end.ident,
                    head.abs(),
                    cross.abs()
                )
            },
        );
        let at = pt(x, below.y + 98.0 + f32::from(index) * 24.0);
        ui.canvas.text(at, plain(13.0, Theme::GREEN).left(), &text);
    }
}
