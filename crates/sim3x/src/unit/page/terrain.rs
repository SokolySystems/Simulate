//! Terrain and obstacles near the aircraft's altitude, from above and along its track.

use sim_glass::{GlassError, MapProjection, Point, Rect, Rgba8, Theme, Ui, pt};

use crate::command::{Command, Setting};
use crate::suite::settings::HazardSetup;

use super::super::View;
use super::super::act::{Act, MapAct};
use super::super::forms::Row;
use super::super::painter::Painter;
use super::super::style::{bold, narrow};
use super::chart_frame::{self, Framing};
use super::layers;

/// Obstacles show up to this range, nautical miles.
const OBSTACLES_NM: f64 = 12.0;
/// Places the profile is sampled at.
const SAMPLES: u8 = 96;

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let suite = view.suite;
    let (rect, side) = area.split_top(area.h * 0.6);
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
        ui.clip(rect, |ui| {
            layers::relief(ui.canvas, suite, &map, &view.cache.relief);
        });
    })?;
    p.scene(|ui| {
        ui.clip(rect, |ui| {
            layers::points(ui.canvas, view, &map, range_nm);
            if range_nm <= OBSTACLES_NM {
                layers::obstacles(ui.canvas, view, &map, true);
            }
            layers::plan(ui.canvas, suite, &map);
            impact(ui, view, &map);
            layers::ownship(ui.canvas, suite, &map);
            chart_frame::chrome(ui, view, &map);
            legend(ui, rect);
        });
        profile(ui, view, side, range_nm);
    })?;
    Ok(Some(map))
}

/// The place a terrain alert is about.
fn impact(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let at = view.suite.hazards.terrain.and_then(|alert| alert.at);
    let Some(at) = at else { return };
    let place = map.project(at.lat_deg, at.lon_deg);
    cross(ui, place, 9.0);
}

pub(super) fn cross(ui: &mut Ui<'_, '_, Act>, at: Point, half: f32) {
    for (width, colour) in [(6.0, Theme::BLACK), (3.0, Theme::RED)] {
        ui.canvas.line(
            pt(at.x - half, at.y - half),
            pt(at.x + half, at.y + half),
            width,
            colour,
        );
        ui.canvas.line(
            pt(at.x + half, at.y - half),
            pt(at.x - half, at.y + half),
            width,
            colour,
        );
    }
}

fn legend(ui: &mut Ui<'_, '_, Act>, rect: Rect) {
    let box_at = Rect::new(rect.x + 6.0, rect.bottom() - 66.0, 62.0, 60.0);
    ui.canvas.fill(box_at, Theme::DARK_SHADE);
    ui.canvas.frame(box_at, 1.0, Theme::EDGE);
    let bands = [
        (Theme::RED, "-100"),
        (Rgba8::rgb(232, 204, 0), "-1000"),
        (Theme::BLACK, ""),
    ];
    for (index, (colour, text)) in (0_u8..).zip(bands) {
        let y = box_at.y + 4.0 + f32::from(index) * 17.5;
        let swatch = Rect::new(box_at.x + 4.0, y, 12.0, 17.0);
        ui.canvas.fill(swatch, colour);
        ui.canvas.frame(swatch, 1.0, Theme::RULE);
        let at = pt(box_at.x + 20.0, y + 17.0);
        ui.canvas.text(at, narrow(9.0, Theme::WHITE).left(), text);
    }
}

/// The ground along the track, with the aircraft at its altitude at the left.
fn profile(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, range_nm: f64) {
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    ui.canvas
        .shade(area, Rgba8::rgb(24, 58, 128), Rgba8::rgb(74, 116, 180));
    let plot = Rect::new(area.x + 46.0, area.y + 8.0, area.w - 56.0, area.h - 30.0);
    let step = range_nm / f64::from(SAMPLES - 1);
    let heights: Vec<f64> = (0..SAMPLES)
        .map(|index| {
            let at = fix.at.moved(fix.track_deg, f64::from(index) * step);
            view.db.terrain_ft(at).unwrap_or(0.0)
        })
        .collect();
    let highest = heights.iter().copied().fold(fix.altitude_ft, f64::max);
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let grain = [500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0]
        .into_iter()
        .find(|grain| (highest - lowest) / grain < 6.0)
        .unwrap_or(10_000.0);
    let floor = (lowest / grain).floor() * grain;
    let top = ((highest * 1.05) / grain).ceil() * grain;
    let y = |ft: f64| plot.bottom() - plot.h * ((ft - floor) / (top - floor)) as f32;
    let x = |index: usize| plot.x + plot.w * index as f32 / f32::from(SAMPLES - 1);
    let grounded = view.suite.sensed.on_ground;
    for (index, pair) in heights.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        let below = fix.altitude_ft - a.max(*b);
        let colour = layers::terrain_colour(below, grounded).unwrap_or(Rgba8::rgb(70, 132, 58));
        let slice = [
            pt(x(index), plot.bottom()),
            pt(x(index), y(*a)),
            pt(x(index + 1) + 0.6, y(*b)),
            pt(x(index + 1) + 0.6, plot.bottom()),
        ];
        ui.canvas.polygon(&slice, colour);
    }
    axes(ui, area, plot, [floor, top, grain], range_nm);
    let nose = pt(plot.x + 12.0, y(fix.altitude_ft));
    let body = [
        pt(nose.x + 10.0, nose.y),
        pt(nose.x - 8.0, nose.y - 4.0),
        pt(nose.x - 12.0, nose.y - 10.0),
        pt(nose.x - 12.0, nose.y + 3.0),
    ];
    ui.canvas
        .edged_polygon(&body, Theme::WHITE, 1.0, Theme::BLACK);
    flight_path(ui, fix, plot, range_nm, &y);
}

fn flight_path(
    ui: &mut Ui<'_, '_, Act>,
    fix: crate::sensed::GpsFix,
    plot: Rect,
    range_nm: f64,
    y: &impl Fn(f64) -> f32,
) {
    if fix.ground_speed_kt < 30.0 {
        return;
    }
    let minutes = (range_nm / fix.ground_speed_kt * 60.0).min(3.0);
    let end = pt(
        plot.x + plot.w * (minutes / 60.0 * fix.ground_speed_kt / range_nm) as f32,
        y(fix.altitude_ft + fix.vertical_fpm * minutes),
    );
    let start = pt(plot.x + 24.0, y(fix.altitude_ft));
    ui.clip(plot, |ui| {
        super::chart_frame::dashed(ui.canvas, &[start, end], 1.8, Theme::WHITE);
    });
}

fn axes(
    ui: &mut Ui<'_, '_, Act>,
    area: Rect,
    plot: Rect,
    [floor, top, grain]: [f64; 3],
    range_nm: f64,
) {
    let rows = ((top - floor) / grain).round().max(1.0) as u8;
    let label = bold(9.5, Theme::WHITE);
    for row in 0..=rows {
        let part = f32::from(row) / f32::from(rows);
        let y = plot.bottom() - plot.h * part;
        ui.canvas.line(
            pt(plot.x, y),
            pt(plot.right(), y),
            1.0,
            Theme::with_alpha(Theme::WHITE, 60),
        );
        let text = format!("{:.0}", floor + f64::from(row) * grain);
        ui.canvas.text(pt(plot.x - 5.0, y), label.right(), &text);
    }
    for quarter in 0..=4_u8 {
        let part = f32::from(quarter) / 4.0;
        let nm = range_nm * f64::from(quarter) / 4.0;
        let at = pt(plot.x + plot.w * part, area.bottom() - 10.0);
        ui.canvas.text(at, label, &chart_frame::range_text(nm));
    }
}

/// Switches one of the terrain and traffic alerts.
pub(super) fn alert(setup: HazardSetup, name: &str, get: fn(&mut HazardSetup) -> &mut bool) -> Row {
    let mut changed = setup;
    let switch = get(&mut changed);
    let on = *switch;
    *switch = !on;
    Row::switch(name, on, Act::Send(Command::Set(Setting::Hazards(changed))))
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let setup = view.suite.settings.hazards;
    vec![
        alert(setup, "Terrain Alerts", |s| &mut s.terrain),
        alert(setup, "Obstacle Alerts", |s| &mut s.obstacles),
        alert(setup, "Descent Rate Alerts", |s| &mut s.descent_rate),
        alert(setup, "Five Hundred Call", |s| &mut s.five_hundred),
        Row::Fact("Caution Elevation".to_owned(), "1000ft Below".to_owned()),
        Row::Fact("Look Ahead Time".to_owned(), "60 Seconds".to_owned()),
    ]
}
