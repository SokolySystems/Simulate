//! The products over the ground of a map.

use sim_glass::{Canvas, GlassError, MapProjection, Rect, Theme, Ui, pt};

use sim3x_avionics::sensed::{Advisory, RadarLoop, Weather, WeatherGrid, WeatherSlice};

use super::super::super::View;
use super::super::super::act::{Act, Page, Tabs, WeatherChoice};
use super::super::super::detail::Shows;
use super::super::super::fields;
use super::super::super::painter::Painter;
use super::super::super::style::bold;
use super::super::{layers, scale_nm};
use super::choice::{self, RadarChoice};
use super::product::Product;

/// Seconds each picture of the loop stays, and how many turns the newest does.
const PICTURE_S: f64 = 0.6;
const NEWEST_TURNS: usize = 3;

/// The products the present page shows on `map`.
pub(crate) fn shown(view: &View<'_>, map: &MapProjection) -> Vec<Product> {
    let setup = &view.suite.settings.map;
    match view.state.page {
        Page::Weather => vec![chosen(view)],
        Page::Map if setup.layers.weather => {
            let range_nm = scale_nm(map);
            let on = |product: &Product| product.is_on_map(&setup.weather, range_nm);
            let areas = Shows::on(view, map).weather_areas();
            let kept = |product: &Product| areas || !product.is_warning();
            let all = Product::ALL.into_iter();
            all.filter(on).filter(kept).collect()
        }
        _ => Vec::new(),
    }
}

/// The product the weather page shows.
pub(super) fn chosen(view: &View<'_>) -> Product {
    let at = view.state.tab(Tabs::Weather);
    Product::ALL.get(at).copied().unwrap_or(Product::Radar)
}

/// The picture of a radar that is shown now: the newest, or the next of the loop.
fn picture<'a>(view: &View<'_>, radar: &'a RadarLoop) -> Option<&'a WeatherGrid> {
    let newest = radar.newest.as_ref();
    if !view.state.hazards.animated {
        return newest;
    }
    let turns = radar.before.len() + NEWEST_TURNS;
    let turn = (view.now_s / PICTURE_S) as usize % turns;
    radar.before.iter().rev().nth(turn).or(newest)
}

/// Age of what is shown of a product, minutes.
pub(super) fn age_min(view: &View<'_>, product: Product) -> Option<f64> {
    let weather = view.suite.sensed.weather.as_ref()?;
    match (product, choice::radar(view)) {
        (Product::Radar, RadarChoice::National) => picture(view, &weather.national),
        (Product::Radar, _) => picture(view, &weather.regional),
        _ => return weather.age_min(product.sent_as(view)),
    }
    .map(|picture| picture.age_min)
}

/// The products that colour the ground, beneath everything else.
pub(crate) fn ground(
    p: &mut Painter<'_>,
    view: &View<'_>,
    map: &MapProjection,
    products: &[Product],
) -> Result<(), GlassError> {
    let Some(weather) = &view.suite.sensed.weather else {
        return Ok(());
    };
    // Clouds lie under the rain that is looked at through them.
    let order = [
        Product::CloudTops,
        Product::Radar,
        Product::Turbulence,
        Product::Icing,
    ];
    for product in order.into_iter().filter(|p| products.contains(p)) {
        let shading = match product {
            Product::CloudTops => {
                let colour = |value| layers::top_ft(value).map(layers::cloud_colour);
                let tops = weather.cloud_tops.as_ref();
                tops.map(|tops| layers::weather_cells(map, tops, colour))
            }
            Product::Radar => {
                let national = picture(view, &weather.national);
                let regional = picture(view, &weather.regional);
                let pictures: Vec<&WeatherGrid> = match choice::radar(view) {
                    RadarChoice::Combined => regional.into_iter().chain(national).collect(),
                    RadarChoice::National => national.into_iter().collect(),
                    RadarChoice::Regional => regional.into_iter().collect(),
                };
                Some(layers::radar(map, &pictures))
            }
            Product::Turbulence => turbulence(view, weather).map(|slice| {
                layers::weather_cells(map, &slice.severity, layers::turbulence_colour)
            }),
            _ => ice(view, weather)
                .map(|slice| layers::weather_cells(map, &slice.severity, layers::ice_colour)),
        };
        p.shade(map.rect, &shading.unwrap_or_default())?;
    }
    Ok(())
}

pub(super) fn turbulence<'a>(view: &View<'_>, weather: &'a Weather) -> Option<&'a WeatherSlice> {
    choice::slice(view, WeatherChoice::Turbulence, &weather.turbulence.of)
}

pub(super) fn ice<'a>(view: &View<'_>, weather: &'a Weather) -> Option<&'a WeatherSlice> {
    choice::slice(view, WeatherChoice::Icing, &weather.icing.of)
}

/// The advisory is one of those `products` show.
pub(super) fn is_wanted(view: &View<'_>, products: &[Product], advisory: &Advisory) -> bool {
    use sim3x_avionics::sensed::AdvisoryKind;
    match advisory.kind {
        AdvisoryKind::Sigmet => products.contains(&Product::Sigmets),
        AdvisoryKind::CentreAdvisory => products.contains(&Product::CentreAdvisories),
        AdvisoryKind::FlightRestriction { .. } => products.contains(&Product::Restrictions),
        AdvisoryKind::Airmet(kind) => {
            let wanted = choice::airmets(view).is_none_or(|wanted| wanted == kind);
            products.contains(&Product::Airmets) && wanted
        }
    }
}

/// The areas the products speak of, beneath the symbols of the map.
pub(crate) fn areas(
    c: &mut Canvas<'_>,
    view: &View<'_>,
    map: &MapProjection,
    products: &[Product],
) {
    let Some(weather) = &view.suite.sensed.weather else {
        return;
    };
    let all = weather.advisories.iter();
    layers::advisories(c, map, all.filter(|a| is_wanted(view, products, a)));
}

/// The symbols of the products, over those of the map.
pub(crate) fn symbols(
    c: &mut Canvas<'_>,
    view: &View<'_>,
    map: &MapProjection,
    products: &[Product],
) {
    let Some(weather) = &view.suite.sensed.weather else {
        return;
    };
    let aloft = &weather.aloft.of;
    for product in products {
        match product {
            Product::Winds => {
                let at_ft = choice::aloft_ft(view, WeatherChoice::Winds);
                layers::winds(c, map, aloft, at_ft);
            }
            Product::Temperatures => {
                let at_ft = choice::aloft_ft(view, WeatherChoice::Temperatures);
                layers::temperatures(c, map, aloft, at_ft, |celsius| {
                    let shown = fields::temperature(view.suite, Some(celsius));
                    format!("{}{}", shown.text, shown.unit)
                });
            }
            Product::Lightning => layers::strikes(c, map, &weather.lightning.of),
            Product::Metars => layers::metars(c, map, &weather.metars),
            Product::PilotReports => layers::pilot_reports(c, map, &weather.pilot_reports),
            Product::Icing => {
                for at in ice(view, weather).iter().flat_map(|s| &s.large_drops) {
                    let at = map.project(at.lat_deg, at.lon_deg);
                    if map.rect.contains(at) {
                        c.disc(at, 3.0, layers::LARGE_DROPS);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Where the weather comes from and how old each product is, in the lower left of a map
/// whose foot is `foot` pixels high.
pub(crate) fn ages(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    map: &MapProjection,
    products: &[Product],
    foot: f32,
) {
    const LINE: f32 = 13.0;
    if products.is_empty() {
        return;
    }
    let silent = view.suite.sensed.weather.is_none();
    let source = if silent { "FIS-B ---" } else { "FIS-B" };
    let mut lines = vec![(source.to_owned(), Theme::WHITE)];
    for product in products.iter().filter(|_| !silent) {
        let age = age_min(view, *product);
        let old = age.is_some_and(|minutes| product.sent_as(view).is_old(minutes));
        let colour = if old { Theme::YELLOW } else { Theme::WHITE };
        lines.push((format!("{} {}", product.short(), written(age)), colour));
    }
    let tall = lines.len() as f32 * LINE;
    let from = map.rect.bottom() - foot - tall - 4.0;
    let widths = lines
        .iter()
        .map(|(line, colour)| ui.canvas.width(bold(9.5, *colour), line));
    let wide = widths.fold(0.0, f32::max) + 9.0;
    let plate = Rect::new(map.rect.x + 2.0, from, wide, tall + 2.0);
    ui.canvas.fill(plate, Theme::DARK_SHADE);
    for ((line, colour), index) in lines.iter().zip(0_u8..) {
        let at = pt(plate.x + 4.0, from + (f32::from(index) + 0.5) * LINE + 1.0);
        ui.canvas.text(at, bold(9.5, *colour).left(), line);
    }
}

/// An age as it is written; dashes where there is nothing.
pub(super) fn written(age_min: Option<f64>) -> String {
    age_min.map_or_else(|| "---".to_owned(), |minutes| format!("{minutes:.0} min"))
}
