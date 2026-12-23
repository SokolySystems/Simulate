//! The moving map.

use sim_glass::{Align, Canvas, GlassError, MapProjection, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::fms::LegKind;
use sim3x_avionics::suite::settings::{MapLayers, MapSetup};

use super::super::View;
use super::super::act::{Act, MapAct, Page, Popup, Setup};
use super::super::fields::enroute;
use super::super::forms::Row;
use super::super::painter::Painter;
use super::super::style::{bold, compass, distance};
use super::chart_frame::{self, Framing};
use super::{features, layers, terrain, traffic};

/// Obstacles show on the map up to this range, nautical miles.
const OBSTACLES_NM: f64 = 3.0;

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let suite = view.suite;
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect: area,
        range_nm,
        ahead: true,
    };
    let Some(map) = chart_frame::frame(suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, area))?;
        return Ok(None);
    };
    p.map(chart_frame::ground(suite, "page", map, range_nm));
    under(p, view, &map, range_nm)?;
    over(p, view, &map, range_nm)?;
    let setup = suite.settings.map;
    p.scene(|ui| {
        ui.clip(area, |ui| {
            if setup.compass_arc && view.state.map.centre.is_none() {
                chart_frame::compass_arc(ui, suite, &map);
            }
            chart_frame::chrome(ui, view, &map);
            traffic::status(ui.canvas, suite, &map);
            features::draw(ui, view, &map);
            if setup.plan_info && view.state.map.cursor.is_none() {
                leg_strip(ui, view, area);
            }
        });
    })?;
    Ok(Some(map))
}

/// What lies on the ground and in the air beneath the symbols.
pub(super) fn under(
    p: &mut Painter<'_>,
    view: &View<'_>,
    map: &MapProjection,
    range_nm: f64,
) -> Result<(), GlassError> {
    let suite = view.suite;
    let shown = suite.settings.map.layers;
    let weather = suite.sensed.weather.as_ref();
    let rain = weather.and_then(|weather| weather.precipitation.as_ref());
    if shown.terrain {
        p.shade(map.rect, &layers::relief(suite, map, &view.cache.relief))?;
    }
    if let Some(rain) = rain.filter(|_| shown.weather) {
        p.shade(map.rect, &layers::precipitation(map, rain))?;
    }
    p.scene(|ui| ui.hit(map.rect, Act::Map(MapAct::Look)))?;
    for part in layers::in_scenes(&layers::airspaces(view, map)) {
        p.scene(|ui| {
            ui.clip(map.rect, |ui| layers::draw_airspaces(ui.canvas, map, part));
        })?;
    }
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            layers::airways(ui.canvas, map, &view.cache.around, range_nm <= 50.0);
            if shown.weather {
                layers::advisories(ui.canvas, suite, map, |_| true);
            }
        });
    })
}

/// The symbols, the plan and the aircraft.
pub(super) fn over(
    p: &mut Painter<'_>,
    view: &View<'_>,
    map: &MapProjection,
    range_nm: f64,
) -> Result<(), GlassError> {
    let suite = view.suite;
    let setup = suite.settings.map;
    let reports = suite.sensed.weather.as_ref().map(|w| w.metars.as_slice());
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            let c = &mut *ui.canvas;
            layers::diagrams(c, view, map);
            if setup.runway_extensions && range_nm <= 12.0 {
                layers::extensions(c, view, map);
            }
            layers::points(c, view, map, range_nm);
            if let Some(reports) = reports.filter(|_| setup.layers.weather) {
                layers::metars(c, map, reports);
            }
            if chart_frame::scale_nm(map) <= OBSTACLES_NM {
                terrain::obstacles(c, view, map);
            }
        });
    })?;
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            let c = &mut *ui.canvas;
            if setup.track_log {
                layers::track_log(c, suite, map);
            }
            layers::rings(c, suite, map);
            layers::plan(c, suite, map);
            traffic::on_map(c, suite, map);
            layers::ownship(c, suite, map);
        });
    })
}

/// What a small map beside the compass shows.
pub(crate) fn small(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection, range_nm: f64) {
    let suite = view.suite;
    if let Some(part) = layers::in_scenes(&layers::airspaces(view, map)).first() {
        layers::draw_airspaces(c, map, part);
    }
    layers::points(c, view, map, range_nm);
    layers::plan(c, suite, map);
    traffic::on_map(c, suite, map);
    layers::ownship(c, suite, map);
}

/// The active leg along the foot of the map. Pressing it opens the plan.
pub(super) fn leg_strip(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (Some(leg), Some(guidance)) = (&view.suite.fms.leg, view.suite.fms.guidance) else {
        return;
    };
    let strip = Rect::new(area.x + 6.0, area.bottom() - 34.0, area.w - 90.0, 28.0);
    ui.canvas.fill(strip, Theme::DARK_SHADE);
    ui.canvas.frame(strip, 1.5, Theme::EDGE);
    let arrow = match leg.kind {
        LegKind::Plan(_) => format!("{} > {}", leg.from_ident, leg.to.point.ident),
        _ => format!("D> {}", leg.to.point.ident),
    };
    let course = compass(guidance.course_deg);
    let nm = distance(guidance.distance_nm);
    let time = guidance.ete_s.map_or_else(|| "__:__".to_owned(), enroute);
    let (name, small) = (bold(12.0, Theme::MAGENTA), bold(8.5, Theme::LABEL));
    ui.canvas.runs(
        strip.centre(),
        Align::Centre,
        &[
            (name, &arrow),
            (small, "    DTK "),
            (name, &course),
            (small, "°    DIS "),
            (name, &nm),
            (small, "NM    ETE "),
            (name, &time),
        ],
    );
    ui.hit(strip, Act::Show(Page::Plan));
}

/// The act that replaces the map's setup by a changed copy.
pub(super) fn changed(setup: MapSetup, change: impl Fn(&mut MapSetup)) -> Act {
    let mut setup = setup;
    change(&mut setup);
    Act::Send(Command::Set(Setting::Map(setup)))
}

/// A switch of one of the map's layers.
pub(super) fn layer(setup: MapSetup, name: &str, get: fn(&mut MapLayers) -> &mut bool) -> Row {
    let mut now = setup.layers;
    let on = *get(&mut now);
    let act = changed(setup, |setup| {
        let switch = get(&mut setup.layers);
        *switch = !*switch;
    });
    Row::switch(name, on, act)
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.map;
    let measure = Act::All(vec![Act::CloseAll, Act::Map(MapAct::Measure)]);
    vec![
        layer(setup, "Topo Shading", |l| &mut l.topography),
        layer(setup, "Terrain", |l| &mut l.terrain),
        layer(setup, "Traffic", |l| &mut l.traffic),
        layer(setup, "Weather", |l| &mut l.weather),
        layer(setup, "Airspace", |l| &mut l.airspace),
        layer(setup, "Airways", |l| &mut l.airways),
        Row::Button("Measure Distance".to_owned(), measure),
        Row::Button(
            "Set Up Map...".to_owned(),
            Act::Instead(Popup::Setup(Setup::Map)),
        ),
    ]
}

/// What stands where the map would when there is something to say instead.
pub(super) fn words(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    ui.canvas.fill(area, Theme::PANEL);
    let at = pt(area.centre().x, area.centre().y);
    ui.canvas.text(at, bold(14.0, Theme::LABEL), words);
}
