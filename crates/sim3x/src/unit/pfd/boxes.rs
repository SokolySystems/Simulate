//! The readouts round the compass: wind, minimums and crew alerts.

use sim_glass::{Align, GroupId, LayerId, Rect, Theme, Ui, polar, pt};

use sim3x_avionics::suite::alerts::AlertLevel;
use sim3x_avionics::suite::settings::WindView;

use super::super::act::{Act, Entry, Popup, Tool};
use super::super::style::{PLATE, compass, flash, flight};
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
    // Where round gauges leave little room, only a set value has its box.
    let crowded = suite.settings.pfd.round_gauges && scene.at.wide;
    if crowded && suite.selections.minimums_ft.is_none() {
        return;
    }
    let centre = scene.at.compass;
    let plate = Rect::new(centre.x + 158.0, centre.y - 132.0, 96.0, 46.0);
    ui.canvas
        .rounded(plate, 5.0, Some(PLATE), Some((1.5, Theme::EDGE)));
    ui.hit(plate, Act::Enter(Entry::Minimums));
    let colour = super::altitude::minimums_colour(suite);
    ui.canvas.text(
        pt(plate.centre().x, plate.y + 14.0),
        flight(10.5, Theme::WHITE),
        "BARO MIN",
    );
    let value = flight(12.0, colour);
    let minimums = suite.selections.minimums_ft;
    let minimums = minimums.map(|ft| format!("{ft:.0}"));
    let shown = minimums.as_deref().map_or((value, "____"), |text| {
        (value.of(GroupId::Selections), text)
    });
    let at = pt(plate.centre().x, plate.y + 33.0);
    let runs = [shown, (flight(8.0, colour), "FT")];
    ui.canvas.runs(at, Align::Centre, &runs);
}

/// The crew alerts, right of the compass.
pub(super) fn alerts(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let alerts = &scene.suite.alerts.crew;
    if alerts.is_empty() {
        return;
    }
    let centre = scene.at.compass;
    // The last line says there are more.
    let more = alerts.len() > ALERTS_SHOWN;
    let lines = alerts.len().min(ALERTS_SHOWN);
    let shown = lines - usize::from(more);
    let height = lines as f32 * ALERT_PX + 10.0;
    let window = Rect::new(centre.x + 146.0, centre.y - 78.0, 128.0, height);
    ui.canvas
        .rounded(window, 5.0, Some(Theme::BLACK), Some((2.0, Theme::EDGE)));
    let seen = Act::Send(Command::Alert(AlertCommand::Acknowledge));
    if more {
        let every = Act::Open(Popup::Tool(Tool::CrewAlerts));
        ui.hit(window, Act::All(vec![seen, every]));
        let foot = pt(window.centre().x, window.bottom() - 6.0);
        let down = [
            foot,
            pt(foot.x - 10.0, foot.y - 13.0),
            pt(foot.x + 10.0, foot.y - 13.0),
        ];
        ui.canvas.polygon(&down, Theme::WHITE);
    } else {
        ui.hit(window, seen);
    }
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
