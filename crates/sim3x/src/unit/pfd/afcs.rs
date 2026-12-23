//! The mode annunciator along the top of the flight instruments.

use sim_glass::{Align, GroupId, LayerId, Rect, Theme, Ui, pt};

use sim3x_avionics::suite::afcs::{Afcs, Disconnect, Lateral, Vertical};

use super::super::act::{Act, Popup};
use super::super::style::{MODE_BOTTOM, MODE_TOP, flash, flight};
use super::Scene;

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let at = &scene.at;
    let width = 312.0;
    let bar = Rect::new(at.centre.x - width / 2.0, at.area.y, width, 30.0);
    ui.canvas.layer(LayerId::Annunciation);
    ui.canvas.shade(bar, MODE_TOP, MODE_BOTTOM);
    ui.canvas.rounded(bar, 4.0, None, Some((1.5, Theme::EDGE)));
    ui.hit(bar, Act::Open(Popup::ModeController));
    let afcs = &scene.suite.afcs;
    let y = bar.centre().y;
    status(ui, afcs, bar, scene.now_s);
    for x in [bar.x + 62.0, bar.x + 152.0] {
        ui.canvas.line(
            pt(x, bar.y + 6.0),
            pt(x, bar.bottom() - 6.0),
            1.5,
            Theme::WHITE,
        );
    }
    lateral(ui, afcs, pt(bar.x + 107.0, y), scene.now_s);
    vertical(ui, afcs, pt(bar.x + 160.0, y), scene.now_s);
}

/// The autopilot's own state, at the left.
fn status(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, bar: Rect, now_s: f64) {
    let at = pt(bar.x + 31.0, bar.centre().y);
    let quick = flash(now_s * 2.0);
    match afcs.disconnect {
        Some(Disconnect::Automatic) => {
            if quick {
                let plate = Rect::centred(at, 44.0, 22.0);
                ui.canvas.fill(plate, Theme::RED);
            }
            ui.canvas.text(at, flight(13.0, Theme::WHITE), "AP");
        }
        Some(Disconnect::Manual(_)) => {
            if quick {
                ui.canvas.text(at, flight(13.0, Theme::YELLOW), "AP");
            }
        }
        None if afcs.testing => {
            ui.canvas.text(at, flight(12.0, Theme::WHITE), "PFT");
        }
        None => {
            let mut words = String::new();
            if afcs.engaged {
                words.push_str("AP");
            }
            if afcs.yaw_damper {
                words.push_str(if afcs.engaged { " YD" } else { "YD" });
            }
            ui.canvas.text(at, flight(12.5, Theme::GREEN), &words);
        }
    }
}

fn lateral(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, at: sim_glass::Point, now_s: f64) {
    let shown = !afcs.director || afcs.flashing.lateral_s <= 0.0 || flash(now_s);
    let armed = afcs.lateral_armed.map(Lateral::label);
    let space = flight(6.0, Theme::WHITE);
    let green = flight(12.5, Theme::GREEN);
    if let Some((lost, _)) = afcs.flashing.lost_lateral {
        let yellow = green.coloured(Theme::YELLOW);
        let text = if flash(now_s) { lost.label() } else { "   " };
        ui.canvas.runs(
            at,
            Align::Centre,
            &[(yellow, text), (space, " "), (green, "ROL")],
        );
        return;
    }
    if !afcs.director {
        return;
    }
    let active = if shown { afcs.lateral.label() } else { "   " };
    let white = green.coloured(Theme::WHITE);
    ui.canvas.runs(
        at,
        Align::Centre,
        &[(green, active), (space, " "), (white, armed.unwrap_or(""))],
    );
}

fn vertical(ui: &mut Ui<'_, '_, Act>, afcs: &Afcs, at: sim_glass::Point, now_s: f64) {
    if !afcs.director {
        return;
    }
    let green = flight(12.5, Theme::GREEN);
    let white = green.coloured(Theme::WHITE);
    let small = flight(7.5, Theme::GREEN);
    let space = flight(6.0, Theme::WHITE);
    let claimed = flight(10.5, Theme::GREEN).of(GroupId::ApTargets);
    let shown = afcs.flashing.vertical_s <= 0.0 || flash(now_s);
    let active = if shown { afcs.vertical.label() } else { "   " };
    let reference = &afcs.reference;
    let (value, unit) = match afcs.vertical {
        Vertical::Altitude => (format!("{:.0}", reference.altitude_ft), "FT"),
        Vertical::VerticalSpeed => (format!("{:+.0}", reference.vs_fpm), "FPM"),
        Vertical::Airspeed => (format!("{:.0}", reference.ias_kt), "KT"),
        _ => (String::new(), ""),
    };
    let armed: Vec<&str> = [afcs.altitude_armed, afcs.path_armed]
        .into_iter()
        .flatten()
        .map(Vertical::label)
        .collect();
    let armed = armed.join(" ");
    let lost = afcs
        .flashing
        .lost_vertical
        .filter(|_| flash(now_s))
        .map_or("", |(mode, _)| mode.label());
    ui.canvas.runs(
        at,
        Align::Left,
        &[
            (green.coloured(Theme::YELLOW), lost),
            (space, if lost.is_empty() { "" } else { " " }),
            (green, active),
            (space, " "),
            (claimed, &value),
            (small, unit),
            (space, "  "),
            (white.sized(11.0), &armed),
        ],
    );
}
