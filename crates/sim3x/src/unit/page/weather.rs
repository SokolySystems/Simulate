//! Weather received over the data link.

mod advisory;
mod choice;
mod legend;
mod pointed;
mod product;
mod reports;
mod sky;
mod status;

use sim_glass::{ButtonLook, GlassError, MapProjection, Rect, Theme, Ui, pt};

use super::super::View;
use super::super::act::{Act, HazardAct, HazardWindow, ListId, MapAct, Popup, Setup, Tabs};
use super::super::forms::{self, Row};
use super::super::painter::Painter;
use super::super::style::bold;
use super::chart_frame::{self, Framing};
use super::{features, layers};
use product::Product;

pub(crate) use advisory::draw as advisory;
pub(crate) use legend::draw as legend;
pub(crate) use pointed::{Pointed, pointed};
pub(crate) use reports::{nearest, notices, report};
pub(crate) use sky::{ages, areas, ground, shown, symbols};
pub(crate) use status::{data_link, data_link_menu, products, stations};

/// Width of the column of products.
const COLUMN_W: f32 = 78.0;
/// Height of a button in it.
const BUTTON_H: f32 = 76.0;

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let (rect, side) = area.split_left(area.w - COLUMN_W);
    p.scene(|ui| column(ui, view, side))?;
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
    let products = shown(view, &map);
    ground(p, view, &map, &products)?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            areas(ui.canvas, view, &map, &products);
            layers::points(ui.canvas, view, &map);
        });
    })?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            symbols(ui.canvas, view, &map, &products);
            layers::plan(ui.canvas, view, &map);
            layers::ownship(ui.canvas, suite, &map);
            chart_frame::chrome(ui, view, &map);
            choice::draw(ui, view, rect, sky::chosen(view));
            features::draw(ui, view, &map);
            if suite.sensed.weather.is_none() {
                let at = pt(rect.centre().x, rect.bottom() - 90.0);
                let style = bold(14.0, Theme::YELLOW);
                ui.canvas.text(at, style, "NO WEATHER DATA");
            }
            ages(ui, view, &map, &products, features::strip_h(view));
        });
    })?;
    Ok(Some(map))
}

/// The column of products, the present one lit.
fn column(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, side: Rect) {
    ui.canvas.fill(side, Theme::PANEL);
    let chosen = sky::chosen(view);
    let place = (ListId::Page, side, BUTTON_H);
    let count = Product::ALL.len();
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        let Some(product) = Product::ALL.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        let look = ButtonLook::default().selected(*product == chosen);
        ui.button_body(cell, look);
        product.icon(ui.canvas, pt(cell.centre().x, cell.y + 21.0));
        let words = Rect::new(cell.x, cell.y + 38.0, cell.w, 32.0);
        ui.lines(words, product.label(), bold(10.0, Theme::WHITE));
        ui.hit(cell, Act::Tab(Tabs::Weather, index));
    });
}

/// The row that lets the radar pictures of the last hour run, or stops them.
pub(super) fn animate(view: &View<'_>) -> Row {
    let on = view.state.hazards.animated;
    Row::switch("Animate Weather", on, Act::Hazard(HazardAct::Animate))
}

/// The row that opens the legend of `product`, or of the first there is.
pub(super) fn legend_row(product: Option<Product>) -> Row {
    let product = product.unwrap_or(Product::Radar);
    let window = Popup::Hazard(HazardWindow::Legend);
    let act = Act::All(vec![legend::turned_to(product), Act::Instead(window)]);
    Row::Button("Weather Legend".to_owned(), act)
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let open = |name: &str, popup| Row::Button(name.to_owned(), Act::Instead(popup));
    vec![
        legend_row(Some(sky::chosen(view))),
        animate(view),
        open("Set Up Map...", Popup::Setup(Setup::Map)),
        open("More Info...", Popup::Hazard(HazardWindow::WeatherInfo)),
    ]
}
