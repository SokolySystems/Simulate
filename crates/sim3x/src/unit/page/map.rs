//! The moving map.

use sim_glass::{Canvas, GlassError, MapProjection, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::settings::{MapLayers, MapSetup};

use super::super::View;
use super::super::act::{Act, HazardWindow, MapAct, Page, Popup, Setup};
use super::super::detail::{DECLUTTERED, Shows};
use super::super::forms::Row;
use super::super::painter::Painter;
use super::super::style::bold;
use super::chart_frame::{self, Framing};
use super::{features, layers, picking, terrain, traffic, weather};

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let suite = view.suite;
    let framing = Framing {
        rect: area,
        range_nm: view.state.map.range_nm(),
        ahead: true,
    };
    let Some(map) = chart_frame::frame(suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, area))?;
        return Ok(None);
    };
    p.map(chart_frame::ground(view, "page", map));
    under(p, view, &map)?;
    p.scene(|ui| ui.clip(area, |ui| layers::view_ahead(ui.canvas, view, &map)))?;
    over(p, view, &map)?;
    let setup = suite.settings.map;
    p.scene(|ui| {
        ui.clip(area, |ui| {
            if setup.compass_arc && view.state.map.centre.is_none() {
                chart_frame::compass_arc(ui, view, &map);
            }
            chart_frame::chrome(ui, view, &map);
            traffic::status(ui.canvas, suite, &map);
            features::draw(ui, view, &map);
            picking::strip(ui, view, &map);
            let foot = plan_info(ui, view, area).max(features::strip_h(view));
            weather::ages(ui, view, &map, &weather::shown(view, &map), foot);
        });
    })?;
    Ok(Some(map))
}

/// What lies on the ground and in the air beneath the symbols.
pub(super) fn under(
    p: &mut Painter<'_>,
    view: &View<'_>,
    map: &MapProjection,
) -> Result<(), GlassError> {
    let suite = view.suite;
    let shown = suite.settings.map.layers;
    let products = weather::shown(view, map);
    if shown.terrain {
        p.shade(map.rect, &layers::relief(suite, map, &view.cache.relief))?;
    }
    weather::ground(p, view, map, &products)?;
    p.scene(|ui| ui.hit(map.rect, Act::Map(MapAct::Look)))?;
    let shows = Shows::on(view, map);
    let spaces = layers::airspaces(view, map);
    for part in layers::in_scenes(&spaces) {
        p.scene(|ui| {
            ui.clip(map.rect, |ui| {
                layers::draw_airspaces(ui.canvas, map, part, shows.ground())
            });
        })?;
    }
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            let room = &mut layers::Room::on(view, map);
            layers::airways(ui.canvas, view, map, room);
            if shows.altitude_labels() {
                layers::airspace_altitudes(ui.canvas, &spaces, shows.ground(), room);
            }
            weather::areas(ui.canvas, view, map, &products);
        });
    })
}

/// The symbols, the plan and the aircraft.
pub(super) fn over(
    p: &mut Painter<'_>,
    view: &View<'_>,
    map: &MapProjection,
) -> Result<(), GlassError> {
    let suite = view.suite;
    let products = weather::shown(view, map);
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            let c = &mut *ui.canvas;
            layers::extensions(c, view, map);
            layers::diagrams(c, view, map);
            layers::points(c, view, map);
            weather::symbols(c, view, map, &products);
            if Shows::on(view, map).obstacles() {
                terrain::obstacles(c, view, map);
            }
        });
    })?;
    p.scene(|ui| {
        ui.clip(map.rect, |ui| {
            let c = &mut *ui.canvas;
            layers::flown::proximity(c, view, map);
            layers::flown::tracks(c, suite, map);
            layers::rings(c, suite, map);
            // A plan that is being changed is drawn as it will be.
            if view.state.draft.is_none() {
                layers::plan(c, view, map);
            }
            traffic::on_map(c, view, map);
            layers::ownship(c, suite, map);
        });
    })
}

/// What a small map beside the compass shows.
pub(crate) fn small(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let suite = view.suite;
    if let Some(part) = layers::in_scenes(&layers::airspaces(view, map)).first() {
        layers::draw_airspaces(c, map, part, Shows::on(view, map).ground());
    }
    layers::points(c, view, map);
    layers::plan(c, view, map);
    traffic::on_map(c, view, map);
    layers::ownship(c, suite, map);
}

/// The two ends of the active leg in a box at the foot of a map, when the pilot wants them
/// there and the pointer's strip leaves the room. Pressing it opens the plan. Gives how much of
/// the map's foot it takes.
pub(super) fn plan_info(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) -> f32 {
    let shown = view.suite.settings.map.plan_info && !view.state.map.points();
    let Some(leg) = view.suite.fms.leg.as_ref().filter(|_| shown) else {
        return 0.0;
    };
    let plate = Rect::centred(pt(area.centre().x, area.bottom() - 26.0), 216.0, 36.0);
    let c = &mut *ui.canvas;
    c.rounded(plate, 6.0, Some(Theme::BLACK), Some((2.0, Theme::EDGE)));
    let at = plate.centre();
    let room = plate.w / 2.0 - 26.0;
    let from = pt(plate.x + 14.0, at.y);
    c.text_within(from, bold(15.0, Theme::WHITE).left(), room, &leg.from_ident);
    let to = pt(plate.right() - 14.0, at.y);
    let name = bold(15.0, Theme::MAGENTA).right();
    c.text_within(to, name, room, &leg.to.point.ident);
    let tip = pt(at.x + 9.0, at.y);
    c.line(
        pt(at.x - 9.0, at.y),
        pt(at.x + 3.0, at.y),
        4.0,
        Theme::MAGENTA,
    );
    let head = [pt(at.x + 1.0, at.y - 7.0), tip, pt(at.x + 1.0, at.y + 7.0)];
    c.polygon(&head, Theme::MAGENTA);
    ui.hit(plate, Act::Show(Page::Plan));
    area.bottom() - plate.y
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

/// How much of the map is removed: a button for each step.
fn declutter(now: u8) -> Row {
    let steps = (0..=DECLUTTERED).map(|step| {
        let name = if step == 0 {
            "0".to_owned()
        } else {
            format!("-{step}")
        };
        (name, step == now, Act::Map(MapAct::Declutter(step)))
    });
    Row::Buttons("Map Detail".to_owned(), steps.collect())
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
        declutter(view.state.map.declutter),
        Row::Button("Measure Distance".to_owned(), measure),
        weather::animate(view),
        Row::Button(
            "More...".to_owned(),
            Act::Instead(Popup::Hazard(HazardWindow::MapMore)),
        ),
        Row::Button(
            "Set Up Map...".to_owned(),
            Act::Instead(Popup::Setup(Setup::Map)),
        ),
    ]
}

/// The rest of the menu.
pub(crate) fn more() -> Vec<Row> {
    vec![weather::legend_row(None)]
}

/// What stands where the map would when there is something to say instead.
pub(super) fn words(ui: &mut Ui<'_, '_, Act>, area: Rect, words: &str) {
    ui.canvas.fill(area, Theme::PANEL);
    let at = pt(area.centre().x, area.centre().y);
    ui.canvas.text(at, bold(14.0, Theme::LABEL), words);
}
