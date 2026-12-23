//! What the satellite receiver hears.

use sim_glass::{Rect, Theme, Ui, polar, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::calendar;
use sim3x_avionics::suite::settings::TimeFormat;

use super::super::super::act::Act;
use super::super::super::fields;
use super::super::super::style::{bold, plain};

/// Side of the square of a satellite, pixels.
const SQUARE: f32 = 22.0;
/// Places for bars there are at least.
const BARS: usize = 12;

/// The time with its seconds, as the pilot has set the clock up.
fn time(suite: &Suite, utc_s: f64) -> String {
    let twelve = suite.settings.time.format == TimeFormat::Twelve;
    let universal = suite.settings.time.format == TimeFormat::Utc;
    let at = utc_s
        + if universal {
            0.0
        } else {
            fields::offset_s(suite)
        };
    let [hour, minute, second] = calendar::time_of_day(at);
    if !twelve {
        return format!("{hour:02}:{minute:02}:{second:02}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{hour}:{minute:02}:{second:02}{half}")
}

/// The constellation, the date and the time, how far the receiver has come, and the
/// strength of each satellite.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let radius = (area.h * 0.27).min(area.w * 0.27);
    let centre = pt(area.x + radius + 26.0, area.y + radius + 22.0);
    sky(ui, suite, centre, radius);
    let x = centre.x + radius + 34.0;
    let utc_s = suite.sensed.utc_s;
    let date = utc_s.map_or_else(|| "__-___-__".to_owned(), |utc| fields::day(suite, utc));
    let now = utc_s.map_or_else(|| "__:__:__".to_owned(), |utc| time(suite, utc));
    let universal = utc_s.map_or_else(
        || "__:__ UTC".to_owned(),
        |utc| {
            let [hour, minute, _] = calendar::time_of_day(utc);
            format!("{hour:02}:{minute:02} UTC")
        },
    );
    let height = suite.sensed.gps.map_or_else(
        || "____ FT".to_owned(),
        |fix| format!("{:.0} FT", fix.altitude_ft),
    );
    let facts = [
        ("Date", date),
        ("Time", now),
        ("", universal),
        ("GPS Altitude", height),
    ];
    let mut y = area.y + 34.0;
    for (name, value) in facts {
        let name_style = plain(12.0, Theme::LABEL).left();
        ui.canvas.text(pt(x, y), name_style, name);
        let at = pt(area.right() - 10.0, y);
        ui.canvas.text(at, bold(14.0, Theme::WHITE).right(), &value);
        y += 30.0;
    }
    let foot = centre.y + radius + 34.0;
    let status = pt(area.centre().x, foot);
    let words = suite.receiver.state.text();
    ui.canvas.text(status, bold(15.0, Theme::WHITE), words);
    let top = foot + 20.0;
    let bars = Rect::new(area.x, top, area.w, area.bottom() - top);
    signals(ui, suite, bars);
}

/// Each satellite where it stands: the rim is the horizon, the inner circle 45° above it.
fn sky(ui: &mut Ui<'_, '_, Act>, suite: &Suite, centre: sim_glass::Point, radius: f32) {
    ui.canvas.ring(centre, radius, 2.0, Theme::EDGE);
    ui.canvas.ring(centre, radius * 0.5, 1.5, Theme::RULE);
    for (name, angle) in ["N", "E", "S", "W"].into_iter().zip(0_u8..) {
        let angle = f32::from(angle) * std::f32::consts::FRAC_PI_2;
        let at = polar(centre, radius + 11.0, angle);
        ui.canvas.text(at, bold(11.0, Theme::WHITE), name);
    }
    for satellite in &suite.sensed.satellites {
        let out = radius * (1.0 - satellite.elevation_deg / 90.0).clamp(0.0, 1.0);
        let at = polar(centre, out, satellite.azimuth_deg.to_radians());
        let (ground, letters) = match (satellite.used, satellite.signal > 0.0) {
            (true, _) => (Theme::GREEN, Theme::BLACK),
            (false, true) => (Theme::DISABLED, Theme::BLACK),
            (false, false) => (Theme::BLACK, Theme::LABEL),
        };
        let square = Rect::centred(at, SQUARE, SQUARE);
        ui.canvas.fill(square, ground);
        ui.canvas.frame(square, 1.0, Theme::EDGE);
        let prn = format!("{:02}", satellite.prn);
        ui.canvas.text(at, bold(11.0, letters), &prn);
    }
}

/// A bar of the strength of each satellite: none while the receiver looks for it, gray
/// when it could be used, green when it is.
fn signals(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let heard = &suite.sensed.satellites;
    let count = heard.len().max(BARS);
    let base = area.bottom() - 22.0;
    let tallest = area.h - 26.0;
    for quarter in 0..=4_u8 {
        let y = base - tallest * f32::from(quarter) / 4.0;
        ui.canvas
            .line(pt(area.x, y), pt(area.right(), y), 1.0, Theme::RULE);
    }
    let wide = area.w / count as f32;
    for index in 0..count {
        let x = area.x + index as f32 * wide;
        let at = pt(x + wide / 2.0, base + 11.0);
        let Some(satellite) = heard.get(index) else {
            ui.canvas.text(at, bold(10.0, Theme::LABEL), "--");
            continue;
        };
        let prn = format!("{:02}", satellite.prn);
        ui.canvas.text(at, bold(10.0, Theme::WHITE), &prn);
        let tall = tallest * satellite.signal.clamp(0.0, 1.0);
        if tall > 0.0 {
            let colour = if satellite.used {
                Theme::GREEN
            } else {
                Theme::DISABLED
            };
            let bar = Rect::new(x + 3.0, base - tall, wide - 6.0, tall);
            ui.canvas.fill(bar, colour);
        }
    }
}
