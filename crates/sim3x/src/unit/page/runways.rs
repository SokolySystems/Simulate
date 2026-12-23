//! An airport's runways.

use std::f32::consts::{FRAC_PI_2, PI};

use sim_glass::{ButtonLook, Point, Rect, Rgba8, Theme, Ui, polar, pt};

use sim3x_avionics::earth::wrap_180;
use sim3x_avionics::navdata::{NavPoint, Runway, RunwayLights, RunwaySurface};

use super::super::View;
use super::super::act::{Act, Tabs};
use super::super::forms;
use super::super::popup::chooser;
use super::super::style::{bold, plain};
use super::chart_frame::{self, Framing};
use super::layers;
use super::waypoint::radios;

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
    let lights = match runway.lights {
        RunwayLights::None => "No Lights",
        RunwayLights::PartTime => "Part Time Lights",
        RunwayLights::FullTime => "Full Time Lights",
        RunwayLights::Unknown => "Lights Unknown",
        RunwayLights::Piloted(khz) => {
            tuner(ui, below, point, khz);
            "Pilot Controlled Lights"
        }
    };
    let surface = match runway.surface {
        RunwaySurface::Unknown => "Surface Unknown".to_owned(),
        surface => format!("{} Surface", surface.word()),
    };
    let lines = [
        surface,
        format!("{:.0} x {:.0}FT", runway.length_ft, runway.width_ft),
        // The database has no traffic patterns.
        "____ Traffic".to_owned(),
        lights.to_owned(),
    ];
    for (index, line) in (0_u8..).zip(lines) {
        let at = pt(below.x + 12.0, below.y + 74.0 + f32::from(index) * 24.0);
        ui.canvas.text(at, plain(13.0, Theme::WHITE).left(), &line);
    }
    winds(ui, view, below, point, runway);
}

/// The button that offers the frequency of the lights to a radio.
fn tuner(ui: &mut Ui<'_, '_, Act>, below: Rect, point: &NavPoint, khz: u32) {
    let button = Rect::new(
        below.x + below.w * 0.5 + 12.0,
        below.y + 8.0,
        below.w * 0.5 - 18.0,
        44.0,
    );
    let text = format!("{:.3}", f64::from(khz) / 1_000.0);
    let look = ButtonLook::default().sized(11.0);
    let act = radios(&format!("{} Lights", point.ident), khz);
    ui.setting(button, "Lights Freq", &text, look, act);
}

/// The wind along and across each end; the end it favours is green.
fn winds(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    below: Rect,
    point: &NavPoint,
    runway: &Runway,
) {
    let x = below.x + below.w * 0.5 + 12.0;
    let title = bold(12.0, Theme::LABEL).left();
    ui.canvas.text(pt(x, below.y + 74.0), title, "Wind");
    let metars = view.suite.sensed.weather.as_ref().map(|w| &w.metars);
    let metar = metars.and_then(|metars| metars.iter().find(|m| m.ident == point.ident));
    let blows = metar.and_then(|metar| Some((metar.wind_deg?, metar.wind_kt, metar.gust_kt)));
    for (index, end) in (0_u8..).zip(&runway.ends) {
        let at = pt(x, below.y + 98.0 + f32::from(index) * 24.0);
        let name = format!("{}: ", end.ident);
        let Some((from, kt, gust)) = blows else {
            let text = format!("{name}____");
            ui.canvas.text(at, plain(13.0, Theme::WHITE).left(), &text);
            continue;
        };
        let off = wrap_180(from - end.course_deg).to_radians();
        let part = |share: f64| {
            let gust = gust.map_or_else(String::new, |gust| format!("G{:.0}", gust * share));
            format!("{:.0}{gust}", kt * share)
        };
        let favoured = off.cos() > 0.0;
        let colour = if favoured { Theme::GREEN } else { Theme::WHITE };
        let style = plain(13.0, colour).left();
        ui.canvas.text(at, style, &name);
        // A wind that slows the landing blows toward the pilot, down the page.
        let along = if favoured { PI } else { 0.0 };
        let across = if off < 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        let mut left = x + ui.canvas.width(style, &name) + 8.0;
        for (turned, share) in [(along, off.cos().abs()), (across, off.sin().abs())] {
            arrow(ui, pt(left, at.y), turned, colour);
            let text = part(share);
            ui.canvas.text(pt(left + 9.0, at.y), style, &text);
            left += ui.canvas.width(style, &text) + 28.0;
        }
        ui.canvas.text(pt(left - 17.0, at.y), style, "KT");
    }
}

/// An arrow that points up, `turned` clockwise.
fn arrow(ui: &mut Ui<'_, '_, Act>, centre: Point, turned: f32, colour: Rgba8) {
    let [tip, tail] = [turned, turned + PI].map(|angle| polar(centre, 7.0, angle));
    ui.canvas.line(tail, tip, 2.0, colour);
    let barbs = [turned + 0.9, turned - 0.9].map(|angle| polar(centre, 5.0, angle));
    let [right, left] = barbs;
    ui.canvas.polygon(&[tip, right, left], colour);
}
