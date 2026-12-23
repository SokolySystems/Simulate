//! Weather received over the data link.

use sim_glass::{ButtonLook, GlassError, MapProjection, Rect, Rgba8, Theme, Ui, pt};

use crate::sensed::AdvisoryKind;

use super::super::View;
use super::super::act::{Act, ListId, MapAct, Popup, Tabs};
use super::super::forms::{self, Row};
use super::super::painter::Painter;
use super::super::style::{bold, plain};
use super::chart_frame::{self, Framing};
use super::features;
use super::layers::{self, conditions, rain_colour};
use super::map::layer;

/// Width of the column of products.
const TABS_W: f32 = 78.0;
/// Age past which a product is shown as old, minutes.
const OLD_MIN: f64 = 37.0;

const PRODUCTS: [&str; 6] = [
    "Radar",
    "METAR",
    "SIGMET",
    "AIRMET",
    "TFR",
    "Pilot\nReports",
];

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let (rect, side) = area.split_left(area.w - TABS_W);
    p.scene(|ui| products(ui, view, side))?;
    let suite = view.suite;
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect,
        range_nm,
        ahead: false,
    };
    let Some(map) = chart_frame::frame(suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, rect))?;
        return Ok(None);
    };
    p.scene(|ui| {
        ui.canvas.fill(rect, Theme::BLACK);
        ui.hit(rect, Act::Map(MapAct::Look));
    })?;
    let product = view.state.tab(Tabs::Weather);
    let weather = suite.sensed.weather.as_ref();
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            let Some(weather) = weather else { return };
            if let (0, Some(rain)) = (product, &weather.precipitation) {
                layers::precipitation(ui.canvas, &map, rain);
            }
            let wanted = |kind| match product {
                2 => kind == AdvisoryKind::Sigmet,
                3 => kind == AdvisoryKind::Airmet,
                4 => kind == AdvisoryKind::FlightRestriction,
                5 => kind == AdvisoryKind::PilotReport,
                _ => false,
            };
            layers::advisories(ui.canvas, suite, &map, wanted);
        });
    })?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            layers::points(ui.canvas, view, &map, range_nm);
            if let (1, Some(weather)) = (product, weather) {
                layers::metars(ui.canvas, &map, &weather.metars);
            }
            layers::plan(ui.canvas, suite, &map);
            layers::ownship(ui.canvas, suite, &map);
            chart_frame::chrome(ui, view, &map);
            features::draw(ui, view, &map);
            if view.state.map.cursor.is_none() {
                foot(ui, view, rect, product);
            }
        });
    })?;
    Ok(Some(map))
}

/// The column of products, the present one lit.
fn products(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, side: Rect) {
    ui.canvas.fill(side, Theme::PANEL);
    let chosen = view.state.tab(Tabs::Weather);
    for (index, name) in PRODUCTS.iter().enumerate() {
        let cell = Rect::new(
            side.x + 3.0,
            side.y + 3.0 + index as f32 * 62.0,
            side.w - 6.0,
            58.0,
        );
        let look = ButtonLook::default().sized(11.5).selected(index == chosen);
        ui.button(cell, name, look, Act::Tab(Tabs::Weather, index));
    }
}

/// The legend and the age of the product, or why there is none.
fn foot(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, rect: Rect, product: usize) {
    let Some(weather) = &view.suite.sensed.weather else {
        let at = pt(rect.centre().x, rect.bottom() - 60.0);
        ui.canvas
            .text(at, bold(14.0, Theme::YELLOW), "NO WEATHER DATA");
        return;
    };
    let count = match product {
        0 => usize::from(weather.precipitation.is_some()),
        1 => weather.metars.len(),
        _ => weather.advisories.len(),
    };
    let age = match product {
        0 => weather.precipitation.as_ref().map(|rain| rain.age_min),
        1 => weather
            .metars
            .iter()
            .map(|metar| metar.age_min)
            .min_by(f64::total_cmp),
        _ => None,
    };
    let left = pt(rect.x + 8.0, rect.bottom() - 14.0);
    let name = PRODUCTS
        .get(product)
        .map_or("", |name| *name)
        .replace('\n', " ");
    let text = match age {
        Some(minutes) => format!("{name}  {minutes:.0} min"),
        None if count == 0 => format!("{name}  ---"),
        None => name,
    };
    let old = age.is_some_and(|minutes| minutes > OLD_MIN);
    let colour = if old { Theme::YELLOW } else { Theme::WHITE };
    let style = bold(11.0, colour).left();
    let wide = ui.canvas.width(style, &text) + 12.0;
    ui.canvas.fill(
        Rect::new(rect.x + 2.0, left.y - 11.0, wide, 22.0),
        Theme::DARK_SHADE,
    );
    ui.canvas.text(left, style, &text);
    match product {
        0 => legend(
            ui,
            pt(rect.x + 8.0, rect.bottom() - 46.0),
            &["Light", "", "Mod", "", "Heavy", "", "Extreme"],
            |level| rain_colour(level + 1),
        ),
        1 => {
            let colours = [
                Theme::GREEN,
                Rgba8::rgb(60, 130, 255),
                Theme::RED,
                Rgba8::rgb(236, 64, 236),
            ];
            let at = pt(rect.x + 8.0, rect.bottom() - 46.0);
            legend(ui, at, &["VFR", "MVFR", "IFR", "LIFR"], |index| {
                colours.get(usize::from(index)).copied()
            });
        }
        _ => {}
    }
}

fn legend(
    ui: &mut Ui<'_, '_, Act>,
    at: sim_glass::Point,
    names: &[&str],
    colour: impl Fn(u8) -> Option<Rgba8>,
) {
    let step = if names.len() > 5 { 40.0 } else { 58.0 };
    for (index, name) in (0_u8..).zip(names) {
        let Some(colour) = colour(index) else {
            continue;
        };
        let box_at = Rect::new(
            at.x + f32::from(index) * step,
            at.y - 10.0,
            step - 2.0,
            18.0,
        );
        ui.canvas.fill(box_at, Theme::with_alpha(colour, 255));
        ui.canvas
            .text_within(box_at.centre(), bold(9.0, Theme::BLACK), box_at.w, name);
    }
}

/// An airport's report and forecast, on its waypoint page.
pub(super) fn report(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, ident: &str) {
    let metars = view.suite.sensed.weather.as_ref().map(|w| &w.metars);
    let metar = metars.and_then(|metars| metars.iter().find(|m| m.ident == ident));
    let Some(metar) = metar else {
        forms::nothing(ui, area, "No Weather Available");
        return;
    };
    let inside = area.inset(12.0);
    let mut y = inside.y + 12.0;
    let flag = Rect::new(inside.right() - 26.0, y - 9.0, 24.0, 18.0);
    ui.canvas.fill(flag, conditions(metar));
    for (title, text) in [("METAR", &metar.text), ("TAF", &metar.forecast)] {
        ui.canvas
            .text(pt(inside.x, y), bold(13.0, Theme::CYAN).left(), title);
        y += 24.0;
        let shown = if text.is_empty() {
            "Not available"
        } else {
            text
        };
        let style = plain(13.0, Theme::WHITE);
        for line in forms::wrapped(ui, style, inside.w, shown) {
            if y > inside.bottom() {
                return;
            }
            ui.canvas.text(pt(inside.x, y), style.left(), &line);
            y += 20.0;
        }
        y += 12.0;
    }
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.map;
    vec![
        Row::Heading("Weather on the Map Page"),
        layer(setup, "Precipitation", |l| &mut l.precipitation),
        layer(setup, "METAR Flags", |l| &mut l.metars),
        layer(setup, "SIGMET / AIRMET / TFR", |l| &mut l.advisories),
        Row::Button(
            "Set Up Map...".to_owned(),
            Act::Instead(Popup::Setup(super::super::act::Setup::Map)),
        ),
    ]
}

/// The reports nearest the aircraft, in the group of what is nearest.
pub(super) fn nearest(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (Some(weather), Some(fix)) = (&view.suite.sensed.weather, view.suite.sensed.gps) else {
        forms::nothing(ui, area, "No Weather Data");
        return;
    };
    let mut reports: Vec<_> = weather
        .metars
        .iter()
        .map(|metar| (metar, fix.at.distance_nm(metar.at)))
        .collect();
    reports.sort_by(|a, b| a.1.total_cmp(&b.1));
    if reports.is_empty() {
        forms::nothing(ui, area, "None Within 200 NM");
        return;
    }
    let place = (ListId::Page, area, 92.0);
    forms::list(ui, view.state, place, reports.len(), |ui, index, cell| {
        let Some((metar, nm)) = reports.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let flag = Rect::new(cell.x + 10.0, cell.y + 8.0, 18.0, 16.0);
        ui.canvas.fill(flag, conditions(metar));
        ui.canvas.text(
            pt(cell.x + 36.0, cell.y + 16.0),
            bold(14.0, Theme::CYAN).left(),
            &metar.ident,
        );
        ui.canvas.text(
            pt(cell.right() - 10.0, cell.y + 16.0),
            bold(12.0, Theme::WHITE).right(),
            &format!("{nm:.1} NM"),
        );
        let style = plain(11.0, Theme::WHITE);
        let lines = forms::wrapped(ui, style, cell.w - 20.0, &metar.text);
        for (line, y) in lines.iter().take(3).zip([38.0, 55.0, 72.0]) {
            ui.canvas
                .text(pt(cell.x + 10.0, cell.y + y), style.left(), line);
        }
        let found = view
            .cache
            .airports
            .iter()
            .find(|a| a.point.ident == metar.ident);
        if let Some(airport) = found {
            let look = super::super::act::PointFor::Look;
            let act = Act::All(vec![
                Act::Tab(Tabs::Waypoint, 3),
                Act::Take(look, Box::new(airport.point.clone())),
            ]);
            ui.hit(cell, act);
        }
    });
}
