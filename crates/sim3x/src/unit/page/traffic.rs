//! Traffic round the aircraft.

use sim_glass::{Point, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::hazards::Threat;

use super::super::View;
use super::super::act::{Act, MapAct};
use super::super::forms::Row;
use super::super::style::{bold, narrow};
use super::super::symbols;
use super::chart_frame::{range_text, zoom_buttons};
use super::terrain::alert;

/// Rings and the traffic in them, `range_nm` at the outer one. The nose is up.
pub(crate) fn scope(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    (centre, radius): (Point, f32),
    range_nm: f64,
) {
    for (part, dots) in [(1.0_f32, 24_u8), (0.5, 12)] {
        let ring = radius * part;
        ui.canvas.ring(centre, ring, 1.2, Theme::EDGE);
        for dot in 0..dots {
            let angle = f32::from(dot) / f32::from(dots) * std::f32::consts::TAU;
            ui.canvas
                .disc(polar(centre, ring, angle), 2.0, Theme::WHITE);
        }
        let at = polar(centre, ring, 0.785);
        let text = range_text(range_nm * f64::from(part));
        let plate = Rect::centred(at, 30.0, 15.0);
        ui.canvas.fill(plate, Theme::BLACK);
        ui.canvas.text(at, bold(9.5, Theme::WHITE), &text);
    }
    symbols::ownship(ui.canvas, centre, 0.0, radius.min(200.0) * 0.1);
    let Some(fix) = suite.sensed.gps else { return };
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let nose = heading.map_or(fix.track_deg, |deg| deg + suite.flight.variation_deg);
    let mut off_scale = false;
    for track in &suite.hazards.traffic {
        let angle = (track.bearing_deg - nose).to_radians() as f32;
        let part = (track.distance_nm / range_nm) as f32;
        if part > 1.0 {
            // A threat past the edge stands on the outer ring.
            if track.threat == Threat::Alert {
                off_scale = true;
                symbols::traffic(ui.canvas, polar(centre, radius, angle), 7.5, track, None);
            }
            continue;
        }
        let at = polar(centre, radius * part, angle);
        let turned = track.traffic.track_deg;
        let turned = turned.map(|deg| (deg - nose).to_radians() as f32);
        symbols::traffic(ui.canvas, at, 7.5, track, turned);
        if radius > 150.0 {
            // The altitude of an aircraft below stands under its symbol.
            let lower = track.above_ft.is_some_and(|ft| ft < -50.0);
            let below = pt(at.x, at.y + if lower { 32.0 } else { 24.0 });
            let name = narrow(9.0, Theme::LABEL);
            ui.canvas.text(below, name, &track.traffic.ident);
        }
    }
    if off_scale {
        let at = pt(centre.x, centre.y + radius * 0.75);
        ui.canvas
            .text(at, bold(12.0, Theme::YELLOW), "TA OFF SCALE");
    }
}

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    ui.canvas.fill(area, Theme::BLACK);
    let radius = area.w.min(area.h) / 2.0 - 28.0;
    let centre = pt(area.centre().x, area.centre().y + 16.0);
    ui.clip(area, |ui| {
        scope(ui, suite, (centre, radius), view.state.map.range_nm());
    });
    let source = Rect::new(area.x + 6.0, area.y + 6.0, 112.0, 48.0);
    ui.canvas.frame(source, 1.0, Theme::EDGE);
    let state = if suite.sensed.traffic.is_some() {
        "ADS: OPER"
    } else {
        "ADS: FAIL"
    };
    let failed = suite.sensed.traffic.is_none();
    let colour = if failed { Theme::YELLOW } else { Theme::WHITE };
    for (line, y) in [(state, 15.0), ("ALT: UNR", 33.0)] {
        let at = pt(source.x + 7.0, source.y + y);
        ui.canvas.text(at, bold(10.5, colour).left(), line);
    }
    let up = pt(area.x + 50.0, area.y + 68.0);
    ui.canvas.text(up, bold(10.5, Theme::WHITE), "HDG UP");
    if failed {
        let at = pt(centre.x, centre.y + radius * 0.5);
        ui.canvas
            .text(at, bold(14.0, Theme::YELLOW), "TRAFFIC UNAVAILABLE");
    }
    if !suite.settings.hazards.traffic {
        let at = pt(centre.x, area.y + 14.0);
        ui.canvas
            .text(at, bold(11.0, Theme::YELLOW), "ALERTS INHIBITED");
    }
    zoom_buttons(
        ui,
        area,
        [Act::Map(MapAct::Zoom(1)), Act::Map(MapAct::Zoom(-1))],
    );
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.hazards;
    vec![
        alert(setup, "Alerts", |s| &mut s.traffic),
        super::map::layer(view.suite.settings.map, "Traffic on Map Page", |l| {
            &mut l.traffic
        }),
    ]
}
