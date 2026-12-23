//! Published charts with the aircraft on them.

use sim_glass::{Chart, ChartView, GlassError, MapContent, MapProjection, MapView, Rect};

use super::super::View;
use super::super::act::{Act, MapAct, Popup, Setup, Tabs};
use super::super::forms::Row;
use super::super::painter::Painter;
use super::super::popup::procedures_airport;
use super::chart_frame::{self, Framing};
use super::{features, layers};
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::settings::ColourMode;

const CHARTS: [(&str, Chart); 3] = [
    ("VFR", Chart::Visual),
    ("IFR Low", Chart::LowEnroute),
    ("IFR High", Chart::HighEnroute),
];

/// Whether the charts are drawn for the night now.
fn night(view: &View<'_>) -> bool {
    match view.suite.settings.display.chart_colours {
        ColourMode::Day => false,
        ColourMode::Night => true,
        ColourMode::Auto => dark(view),
    }
}

/// By the clock where the aircraft is, between seven in the evening and six.
fn dark(view: &View<'_>) -> bool {
    let (Some(utc), Some(fix)) = (view.suite.sensed.utc_s, view.suite.sensed.gps) else {
        return false;
    };
    let hour = (utc / 3_600.0 + fix.at.lon_deg / 15.0).rem_euclid(24.0);
    !(6.0..19.0).contains(&hour)
}

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let names = CHARTS.map(|(name, _)| name);
    let mut body = area;
    p.scene(|ui| {
        let (bar, _) = area.split_top(40.0);
        ui.canvas.fill(bar, sim_glass::Theme::PANEL);
        body = super::super::forms::tabs(ui, view.state, area, Tabs::Chart, &names);
    })?;
    let suite = view.suite;
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect: body,
        range_nm,
        ahead: false,
    };
    // A chart is read with its lettering upright.
    let mut look = view.state.map.clone();
    look.north_up = false;
    let Some(fix) = suite.sensed.gps.map(|fix| fix.at) else {
        p.scene(|ui| layers::no_position(ui.canvas, body))?;
        return Ok(None);
    };
    let map = chart_frame::looking_at(look.centre.unwrap_or(fix), 0.0, framing);
    let chosen = view.state.tab(Tabs::Chart).min(CHARTS.len() - 1);
    let chart = CHARTS
        .get(chosen)
        .map_or(Chart::Visual, |(_, chart)| *chart);
    let content = MapContent::Chart(ChartView {
        projection: map,
        chart,
        night: night(view),
    });
    p.map(MapView {
        id: "chart".to_owned(),
        rect: body,
        content,
    });
    p.scene(|ui| {
        ui.hit(body, Act::Map(MapAct::Look));
        ui.clip(body, |ui| {
            layers::plan(ui.canvas, suite, &map);
            if suite.settings.map.layers.traffic {
                layers::traffic(ui.canvas, suite, &map);
            }
            layers::ownship(ui.canvas, suite, &map);
            chart_frame::chrome(ui, view, &map);
            features::draw(ui, view, &map);
        });
    })?;
    Ok(Some(map))
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let mut rows = vec![Row::Button(
        "Chart Colors...".to_owned(),
        Act::Instead(Popup::Setup(Setup::Display)),
    )];
    if let Some(airport) = procedures_airport(view) {
        rows.push(Row::Button(
            format!("Procedures at {airport}..."),
            Act::Instead(Popup::Procedures {
                airport,
                kind: ProcedureKind::Approach,
            }),
        ));
    }
    rows
}
