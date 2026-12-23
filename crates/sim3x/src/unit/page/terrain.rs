//! Terrain and obstacles near the aircraft's altitude, from above and along its track.

mod obstacle;
mod profile;

use sim_glass::{Canvas, GlassError, MapProjection, Point, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::suite::settings::{CautionElevation, LookAhead};

use super::super::View;
use super::super::act::{Act, HazardWindow, MapAct, Popup};
use super::super::detail::Shows;
use super::super::forms::Row;
use super::super::painter::Painter;
use super::super::style::{bold, narrow};
use super::alerting::{ALERTS, choice, switch};
use super::chart_frame::{self, Framing};
use super::layers::{self, Bands};
use super::warning::level_colour;

pub(crate) use obstacle::draw as obstacles;

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let suite = view.suite;
    let above = if suite.settings.hazards.terrain.profile {
        area.h * 0.6
    } else {
        area.h
    };
    let (rect, side) = area.split_top(above);
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect,
        range_nm,
        ahead: true,
    };
    let Some(map) = chart_frame::frame(suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, area))?;
        return Ok(None);
    };
    p.scene(|ui| {
        ui.canvas.fill(rect, Theme::BLACK);
        ui.hit(rect, Act::Map(MapAct::Look));
    })?;
    p.shade(rect, &layers::relief(suite, &map, &view.cache.relief))?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            layers::points(ui.canvas, view, &map);
            layers::plan(ui.canvas, view, &map);
            if Shows::on(view, &map).obstacles() {
                obstacle::draw(ui.canvas, view, &map);
            }
        });
    })?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            impact(ui, view, &map);
            layers::ownship(ui.canvas, suite, &map);
            chart_frame::chrome(ui, view, &map);
            scale(ui, view, rect);
            if !suite.settings.hazards.terrain.alerts {
                let at = pt(rect.centre().x, rect.y + 14.0);
                let words = bold(11.0, Theme::YELLOW);
                ui.canvas.text(at, words, "ALERTS INHIBITED");
            }
            // Without a height nothing here can be compared with the ground.
            if suite.sensed.gps.is_none() {
                layers::crossed(ui.canvas, rect, 3.0);
            }
        });
        if side.h > 1.0 {
            profile::draw(ui, view, side, range_nm);
        }
    })?;
    Ok(Some(map))
}

/// The place a terrain alert is about.
fn impact(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let alert = view.suite.hazards.terrain;
    let Some((alert, at)) = alert.and_then(|alert| Some((alert, alert.at?))) else {
        return;
    };
    let place = map.project(at.lat_deg, at.lon_deg);
    cross(ui.canvas, place, 9.0, level_colour(alert.level));
}

pub(super) fn cross(c: &mut Canvas<'_>, at: Point, half: f32, colour: Rgba8) {
    for (width, colour) in [(6.0, Theme::BLACK), (3.0, colour)] {
        for side in [-1.0_f32, 1.0] {
            let from = pt(at.x - side * half, at.y - half);
            let to = pt(at.x + side * half, at.y + half);
            c.line(from, to, width, colour);
        }
    }
}

/// What the colours mean, in feet above the aircraft.
fn scale(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, rect: Rect) {
    const STEP: f32 = 18.0;
    let Some(bands) = Bands::of(view.suite) else {
        return;
    };
    let listed = bands.listed(view.suite.settings.hazards.terrain.caution.ft());
    let tall = 26.0 + STEP * (listed.len() as f32 + 1.0);
    let plate = Rect::new(rect.x + 6.0, rect.bottom() - tall - 6.0, 66.0, tall);
    ui.canvas.fill(plate, Theme::DARK_SHADE);
    ui.canvas.frame(plate, 1.0, Theme::EDGE);
    let title = pt(plate.centre().x, plate.y + 11.0);
    ui.canvas.text(title, bold(10.0, Theme::WHITE), "Scale");
    let safe = (0.0, Theme::BLACK, 0.0);
    let from_top = listed.iter().rev().chain([&safe]);
    for (index, (_, colour, above)) in (0_u8..).zip(from_top) {
        let y = plate.y + 22.0 + f32::from(index) * STEP;
        let swatch = Rect::new(plate.x + 4.0, y, 12.0, STEP);
        ui.canvas.fill(swatch, *colour);
        ui.canvas.frame(swatch, 1.0, Theme::RULE);
        if usize::from(index) < listed.len() {
            // Written at the edge the colour begins at.
            let at = pt(plate.x + 20.0, y + STEP);
            let text = format!("{above:+.0}ft");
            ui.canvas.text(at, narrow(9.5, Theme::WHITE).left(), &text);
        }
    }
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    const BELOW: [(&str, CautionElevation); 3] = [
        ("500ft Below", CautionElevation::Below500),
        ("750ft Below", CautionElevation::Below750),
        ("1000ft Below", CautionElevation::Below1000),
    ];
    const AHEAD: [(&str, LookAhead); 3] = [
        ("60 Seconds", LookAhead::Seconds60),
        ("90 Seconds", LookAhead::Seconds90),
        ("120 Seconds", LookAhead::Seconds120),
    ];
    let setup = view.suite.settings.hazards;
    let terrain = setup.terrain;
    vec![
        choice(
            setup,
            "Caution Elevation",
            terrain.caution,
            &BELOW,
            |s, v| {
                s.terrain.caution = v;
            },
        ),
        choice(
            setup,
            "Look Ahead Time",
            terrain.look_ahead,
            &AHEAD,
            |s, v| {
                s.terrain.look_ahead = v;
            },
        ),
        Row::Button(
            "Alert Sensitivity...".to_owned(),
            Act::Open(Popup::Hazard(HazardWindow::Sensitivity)),
        ),
        switch(setup, "Alerts", ALERTS, |s| &mut s.terrain.alerts),
        switch(setup, "Profile View", ["On", "Off"], |s| {
            &mut s.terrain.profile
        }),
    ]
}
