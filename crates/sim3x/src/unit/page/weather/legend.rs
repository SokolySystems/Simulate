//! What the colours and the symbols of the products mean.

use sim_glass::{Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::sensed::{AdvisoryKind, AirmetKind, Intensity, Reported, SkyCover};

use super::super::super::View;
use super::super::super::act::{Act, Tabs, WeatherChoice};
use super::super::super::style::bold;
use super::super::chart_frame::dashed;
use super::super::layers;
use super::choice::turner;
use super::product::Product;

/// The products that have a legend: the temperatures are lettered.
const PRODUCTS: [Product; 12] = [
    Product::Radar,
    Product::CloudTops,
    Product::Winds,
    Product::Lightning,
    Product::Metars,
    Product::Airmets,
    Product::CentreAdvisories,
    Product::Sigmets,
    Product::Restrictions,
    Product::PilotReports,
    Product::Turbulence,
    Product::Icing,
];

/// Opens at the legend of `product`.
pub(super) fn turned_to(product: Product) -> Act {
    let at = PRODUCTS.iter().position(|p| *p == product).unwrap_or(0);
    Act::Tab(Tabs::Sky(WeatherChoice::Legend), at)
}

/// The inside of the window.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, inside: Rect) {
    let choice = Tabs::Sky(WeatherChoice::Legend);
    let now = view.state.tab(choice);
    let names = PRODUCTS.map(|product| match product {
        Product::Radar => product.short().to_owned(),
        _ => product.label().replace('\n', " "),
    });
    let (head, body) = inside.split_top(56.0);
    turner(ui, head.inset(4.0), (now, &names), |to| {
        Act::Tab(choice, to)
    });
    let body = body.inset(10.0);
    match PRODUCTS.get(now).copied().unwrap_or(Product::Radar) {
        Product::CloudTops => clouds(ui, body),
        Product::Winds => winds(ui, body),
        Product::Lightning => {
            let at = row(ui, body, 0, "Strike in the Last 7 Minutes");
            layers::bolt(ui.canvas, at, 13.0);
        }
        Product::Metars => flags(ui, body),
        product @ (Product::Airmets
        | Product::CentreAdvisories
        | Product::Sigmets
        | Product::Restrictions) => outlines(ui, body, product),
        Product::PilotReports => pilot_reports(ui, body),
        Product::Turbulence => {
            let names = ["Light", "Moderate", "Severe", "Extreme"];
            let levels = names.into_iter().zip(2..);
            patches(ui, body, levels, layers::turbulence_colour);
        }
        Product::Icing => {
            let names = ["Trace", "Light", "Moderate", "Heavy"];
            patches(ui, body, names.into_iter().zip(1..), layers::ice_colour);
            let at = row(ui, body, 4, "Supercooled Large Droplets");
            for x in [-16.0, 0.0, 16.0] {
                let colour = layers::LARGE_DROPS;
                ui.canvas.disc(pt(at.x + x, at.y), 3.0, colour);
            }
        }
        _ => radar(ui, body),
    }
}

/// The name of a row, and the place of its symbol.
fn row(ui: &mut Ui<'_, '_, Act>, body: Rect, index: u8, name: &str) -> Point {
    let y = body.y + 20.0 + f32::from(index) * 38.0;
    let style = bold(12.5, Theme::WHITE).left();
    ui.canvas
        .text_within(pt(body.x, y), style, body.w - 150.0, name);
    pt(body.right() - 70.0, y)
}

/// A bar of colours, the least at the left, with what its ends mean.
fn bar(ui: &mut Ui<'_, '_, Act>, at: Point, colours: &[Rgba8], ends: [&str; 2]) {
    const WIDE: f32 = 150.0;
    let step = WIDE / colours.len().max(1) as f32;
    let left = at.x + 70.0 - WIDE;
    for (index, colour) in colours.iter().enumerate() {
        let cell = Rect::new(left + index as f32 * step, at.y - 18.0, step + 0.5, 36.0);
        ui.canvas.fill(cell, Theme::with_alpha(*colour, 255));
    }
    let style = bold(10.0, Theme::WHITE);
    let [least, most] = ends;
    ui.canvas.text(pt(left, at.y + 28.0), style.left(), least);
    ui.canvas
        .text(pt(left + WIDE, at.y + 28.0), style.right(), most);
}

fn radar(ui: &mut Ui<'_, '_, Act>, body: Rect) {
    let at = row(ui, body, 0, "Precipitation");
    let colours: Vec<Rgba8> = (1..=7).filter_map(layers::rain_colour).collect();
    bar(ui, at, &colours, ["Light", "Heavy"]);
    let y = at.y + 48.0;
    ui.canvas
        .line(pt(body.x, y), pt(body.right(), y), 1.0, Theme::RULE);
    let below = Rect::new(body.x, body.y + 70.0, body.w, body.h - 70.0);
    let at = row(ui, below, 0, "No Radar Coverage");
    bar(ui, at, &[layers::NOT_COVERED], ["", ""]);
}

fn clouds(ui: &mut Ui<'_, '_, Act>, body: Rect) {
    let at = row(ui, body, 0, "Cloud Tops");
    // The steps of the forecast: 1,500 feet up to 15,000, then 3,000.
    let steps = (1..=10).map(|step| f64::from(step) * 1_500.0);
    let steps = steps.chain([18_000.0, 21_000.0, 24_000.0]);
    let colours: Vec<Rgba8> = steps.map(layers::cloud_colour).collect();
    bar(ui, at, &colours, ["1,500ft", "24,000ft"]);
}

fn winds(ui: &mut Ui<'_, '_, Act>, body: Rect) {
    let rows = [
        ("Less Than 5 kt", 3.0),
        ("5 kt", 5.0),
        ("10 kt", 10.0),
        ("25 kt", 25.0),
        ("50 kt", 50.0),
        ("70 kt", 70.0),
    ];
    for (index, (name, speed_kt)) in (0_u8..).zip(rows) {
        let at = row(ui, body, index, name);
        let east = std::f32::consts::FRAC_PI_2;
        layers::barb(ui.canvas, pt(at.x - 20.0, at.y - 4.0), east, speed_kt);
    }
}

fn flags(ui: &mut Ui<'_, '_, Act>, body: Rect) {
    let rows = [
        ("VFR", [Some(10.0), None]),
        ("Marginal VFR", [Some(4.0), None]),
        ("IFR", [Some(2.0), None]),
        ("Low IFR", [Some(0.5), None]),
        ("Not Enough Information", [None, None]),
    ];
    for (index, (name, [visibility, ceiling])) in (0_u8..).zip(rows) {
        let at = row(ui, body, index, name);
        let colour = layers::flight_conditions(ceiling, visibility);
        layers::flag(ui.canvas, pt(at.x + 9.0, at.y - 5.0), colour);
    }
}

fn outlines(ui: &mut Ui<'_, '_, Act>, body: Rect, product: Product) {
    let rows: Vec<(&str, AdvisoryKind)> = match product {
        Product::Airmets => AirmetKind::ALL
            .map(|kind| (kind.name(), AdvisoryKind::Airmet(kind)))
            .to_vec(),
        Product::CentreAdvisories => vec![("Center WX Advisory", AdvisoryKind::CentreAdvisory)],
        Product::Restrictions => [("Active", true), ("Not Yet Active", false)]
            .map(|(name, active)| (name, AdvisoryKind::FlightRestriction { active }))
            .to_vec(),
        _ => vec![("SIGMET", AdvisoryKind::Sigmet)],
    };
    for (index, (name, kind)) in (0_u8..).zip(rows) {
        let at = row(ui, body, index, name);
        let ends = [pt(at.x - 62.0, at.y), pt(at.x + 62.0, at.y)];
        let colour = layers::advisory_colour(kind);
        if product == Product::Restrictions {
            ui.canvas.path(&ends, 3.0, colour);
        } else {
            dashed(ui.canvas, &ends, 2.5, colour);
        }
    }
}

fn patches(
    ui: &mut Ui<'_, '_, Act>,
    body: Rect,
    levels: impl Iterator<Item = (&'static str, u8)>,
    colour: impl Fn(u8) -> Option<Rgba8>,
) {
    for (index, (name, level)) in (0_u8..).zip(levels) {
        let at = row(ui, body, index, name);
        let patch = Rect::centred(at, 124.0, 28.0);
        let colour = colour(level).unwrap_or(Theme::BLACK);
        ui.canvas.fill(patch, Theme::with_alpha(colour, 255));
    }
}

fn pilot_reports(ui: &mut Ui<'_, '_, Act>, body: Rect) {
    const ICE: [Intensity; 8] = [
        Intensity::Negligible,
        Intensity::Trace,
        Intensity::TraceToLight,
        Intensity::Light,
        Intensity::LightToModerate,
        Intensity::Moderate,
        Intensity::ModerateToSevere,
        Intensity::Severe,
    ];
    const SKY: [(SkyCover, &str); 7] = [
        (SkyCover::Unknown, "Unknown"),
        (SkyCover::Clear, "Clear"),
        (SkyCover::Few, "Few"),
        (SkyCover::Scattered, "Scattered"),
        (SkyCover::Broken, "Broken"),
        (SkyCover::Overcast, "Overcast"),
        (SkyCover::InCloud, "IMC"),
    ];
    const BUMPS: [Intensity; 7] = [
        Intensity::Negligible,
        Intensity::Light,
        Intensity::LightToModerate,
        Intensity::Moderate,
        Intensity::ModerateToSevere,
        Intensity::Severe,
        Intensity::Extreme,
    ];
    let columns: [(&str, Vec<(Reported, &str)>); 3] = [
        (
            "Icing",
            ICE.map(|how| (Reported::Icing(how), how.name())).to_vec(),
        ),
        (
            "Sky",
            SKY.map(|(cover, name)| (Reported::Sky(cover), name))
                .to_vec(),
        ),
        (
            "Turbulence",
            BUMPS
                .map(|how| (Reported::Turbulence(how), how.name()))
                .to_vec(),
        ),
    ];
    let wide = body.w / 3.0;
    for (column, (title, rows)) in (0_u8..).zip(columns) {
        let x = body.x + f32::from(column) * wide;
        ui.canvas
            .text(pt(x, body.y + 8.0), bold(12.0, Theme::CYAN).left(), title);
        for (index, (of, name)) in (0_u8..).zip(rows) {
            let y = body.y + 36.0 + f32::from(index) * 31.0;
            layers::pilot_report(ui.canvas, pt(x + 13.0, y), of);
            let style = bold(9.5, Theme::WHITE).left();
            ui.canvas
                .text_within(pt(x + 30.0, y), style, wide - 34.0, name);
        }
    }
}
