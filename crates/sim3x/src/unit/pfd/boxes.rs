//! The readouts round the compass: wind, minimums, bearings and crew alerts.

use sim_glass::{Align, GroupId, LayerId, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::suite::alerts::AlertLevel;
use sim3x_avionics::suite::nav::BearingSource;
use sim3x_avionics::suite::settings::WindView;

use super::super::act::{Act, Entry};
use super::super::style::{PLATE, compass, distance, flash, flight};
use super::Scene;
use sim3x_avionics::command::{AlertCommand, Command};

/// Crew alerts shown at once.
const ALERTS_SHOWN: usize = 7;
/// Height of a crew alert's line.
const ALERT_PX: f32 = 19.0;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    ui.canvas.layer(LayerId::Annunciation);
    wind(ui, scene);
    minimums(ui, scene);
    bearings(ui, scene);
    alerts(ui, scene);
    miscompares(ui, scene);
}

fn wind(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let view = suite.settings.pfd.wind;
    if view == WindView::Off {
        return;
    }
    let centre = scene.at.compass;
    let plate = Rect::new(centre.x - 248.0, centre.y - 132.0, 92.0, 48.0);
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.0, Theme::EDGE)));
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let (Some(wind), Some(heading)) = (suite.flight.wind, heading) else {
        ui.lines(plate, "NO WIND\nDATA", flight(9.0, Theme::WHITE));
        return;
    };
    let heading_true = heading + suite.flight.variation_deg;
    let white = flight(11.0, Theme::WHITE).of(GroupId::Wind);
    let unit = flight(7.5, Theme::WHITE);
    let right = plate.right() - 6.0;
    let (upper, lower) = (plate.y + 14.0, plate.y + 34.0);
    match view {
        WindView::Components => {
            let head = wind.head_kt(heading_true);
            let cross = wind.from_right_kt(heading_true);
            let up = if head >= 0.0 { 1.0 } else { -1.0 };
            arrow(
                ui,
                pt(plate.x + 20.0, upper),
                if up > 0.0 { 180.0 } else { 0.0 },
            );
            let side = if cross >= 0.0 { 270.0 } else { 90.0 };
            arrow(ui, pt(plate.x + 20.0, lower), side);
            for (y, kt) in [(upper, head), (lower, cross)] {
                let text = format!("{:.0}", kt.abs());
                ui.canvas
                    .runs(pt(right, y), Align::Right, &[(white, &text), (unit, "KT")]);
            }
        }
        _ => {
            let from = wind.from_deg() - suite.flight.variation_deg;
            arrow(
                ui,
                pt(plate.x + 20.0, plate.centre().y),
                (wind.from_deg() + 180.0 - heading_true) as f32,
            );
            let speed = format!("{:.0}", wind.speed_kt());
            let from = format!("{}°", compass(from));
            ui.canvas.runs(
                pt(right, upper),
                Align::Right,
                &[(white, &speed), (unit, "KT")],
            );
            ui.canvas.runs(
                pt(right, lower),
                Align::Right,
                &[(white, &from), (unit, "M")],
            );
        }
    }
}

/// An arrow pointing `deg` clockwise from up.
fn arrow(ui: &mut Ui<'_, '_, Act>, at: sim_glass::Point, deg: f32) {
    let angle = deg.to_radians();
    let tip = polar(at, 14.0, angle);
    let tail = polar(at, -14.0, angle);
    ui.canvas.line(tail, tip, 2.0, Theme::WHITE);
    let head = [
        tip,
        polar(tip, 11.0, angle + 2.7),
        polar(tip, 11.0, angle - 2.7),
    ];
    ui.canvas.polygon(&head, Theme::WHITE);
}

fn minimums(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let Some(minimums) = suite.selections.minimums_ft else {
        return;
    };
    let centre = scene.at.compass;
    let plate = Rect::new(centre.x + 158.0, centre.y - 132.0, 96.0, 46.0);
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.5, Theme::EDGE)));
    ui.hit(plate, Act::Enter(Entry::Minimums));
    let colour = if suite.alerts.at_minimums {
        Theme::YELLOW
    } else {
        Theme::CYAN
    };
    ui.canvas.text(
        pt(plate.centre().x, plate.y + 14.0),
        flight(10.5, Theme::WHITE),
        "BARO MIN",
    );
    let text = format!("{minimums:.0}");
    ui.canvas.runs(
        pt(plate.centre().x, plate.y + 33.0),
        Align::Centre,
        &[
            (flight(12.0, colour).of(GroupId::Selections), &text),
            (flight(8.0, colour), "FT"),
        ],
    );
}

/// What the bearing pointers point at, in the lower corners.
fn bearings(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let nav = &scene.suite.nav;
    let centre = scene.at.compass;
    let bottom = scene.at.area.bottom() - 25.0;
    for (index, (source, bearing)) in nav.bearing_sources.iter().zip(&nav.bearings).enumerate() {
        if *source == BearingSource::Off {
            continue;
        }
        let left = index == 0;
        let x = if left {
            centre.x - 262.0
        } else {
            centre.x + 82.0
        };
        let plate = Rect::new(x, bottom, 180.0, 24.0);
        ui.canvas.rounded(plate, 5.0, Some(PLATE), None);
        let name = match source {
            BearingSource::Vloc(n) => format!("NAV{}", n + 1),
            BearingSource::Gps => "GPS".to_owned(),
            BearingSource::NearestAirport => "NRST".to_owned(),
            BearingSource::BestAirport => "BEST".to_owned(),
            BearingSource::Off => String::new(),
        };
        let y = plate.centre().y;
        let known = !bearing.ident.is_empty();
        let ident = if known {
            bearing.ident.as_str()
        } else {
            "NO DATA"
        };
        let reach = bearing
            .distance_nm
            .map_or(name.clone(), |nm| format!("{}NM", distance(nm)));
        let (outer, mark) = if left {
            (plate.x + 6.0, plate.right() - 20.0)
        } else {
            (plate.right() - 6.0, plate.x + 20.0)
        };
        let style = flight(9.5, Theme::WHITE);
        let style = if left { style.left() } else { style.right() };
        let style = if bearing.distance_nm.is_some() {
            style.of(GroupId::BearingPointers)
        } else {
            style
        };
        ui.canvas.text(pt(outer, y), style, &reach);
        ui.canvas
            .text(pt(plate.centre().x, y), flight(10.5, Theme::CYAN), ident);
        small_pointer(ui, pt(mark, y), !left);
    }
}

/// The pointer's own shape, to tell the two apart.
fn small_pointer(ui: &mut Ui<'_, '_, Act>, at: sim_glass::Point, double: bool) {
    let c = &mut *ui.canvas;
    let lines: &[f32] = if double { &[-2.5, 2.5] } else { &[0.0] };
    for dy in lines {
        c.line(
            pt(at.x - 13.0, at.y + dy),
            pt(at.x + 13.0, at.y + dy),
            1.6,
            Theme::CYAN,
        );
    }
    let head = [
        pt(at.x - 5.0, at.y - 7.0),
        pt(at.x - 13.0, at.y),
        pt(at.x - 5.0, at.y + 7.0),
    ];
    c.path(&head, 1.6, Theme::CYAN);
}

/// The crew alerts, right of the compass.
fn alerts(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let alerts = &scene.suite.alerts.crew;
    if alerts.is_empty() {
        return;
    }
    let centre = scene.at.compass;
    let shown = alerts.len().min(ALERTS_SHOWN);
    let height = shown as f32 * ALERT_PX + 10.0;
    let window = Rect::new(centre.x + 146.0, centre.y - 78.0, 128.0, height);
    ui.canvas
        .rounded(window, 5.0, Some(Theme::BLACK), Some((2.0, Theme::EDGE)));
    ui.hit(window, Act::Send(Command::Alert(AlertCommand::Acknowledge)));
    for (index, alert) in alerts.iter().take(shown).enumerate() {
        let y = window.y + 5.0 + (index as f32 + 0.5) * ALERT_PX;
        let (colour, urgent) = match alert.level {
            AlertLevel::Warning => (Theme::RED, true),
            AlertLevel::Caution => (Theme::YELLOW, false),
            AlertLevel::Advisory => (Theme::WHITE, false),
        };
        let mut style = flight(10.5, colour).left();
        if urgent && !alert.acknowledged && flash(scene.now_s * 2.0) {
            let line = Rect::new(window.x + 3.0, y - ALERT_PX / 2.0, window.w - 6.0, ALERT_PX);
            ui.canvas.fill(line, Theme::RED);
            style = style.coloured(Theme::WHITE);
        }
        ui.canvas.text(pt(window.x + 8.0, y), style, &alert.text);
    }
}

/// The quantities the standby disagrees about.
fn miscompares(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let names = &scene.suite.status.miscompares;
    if names.is_empty() {
        return;
    }
    let area = scene.at.area;
    let height = names.len() as f32 * 17.0 + 8.0;
    let window = Rect::new(
        area.right() - 140.0,
        area.bottom() - height - 34.0,
        132.0,
        height,
    );
    ui.canvas.fill(window, Theme::BLACK);
    ui.canvas.frame(window, 1.5, Theme::EDGE);
    for (index, name) in names.iter().enumerate() {
        let y = window.y + 4.0 + (index as f32 + 0.5) * 17.0;
        let text = format!("{name} MISCOMP");
        ui.canvas.text(
            pt(window.x + 7.0, y),
            flight(9.5, Theme::YELLOW).left(),
            &text,
        );
    }
}
