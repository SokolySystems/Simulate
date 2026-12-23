//! The bar along the bottom.

use sim_glass::{Align, LayerId, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::settings::{DataField, FlightField};

use super::super::act::{Act, Popup};
use super::super::fields;
use super::super::style::{BAR, bold, duration, flash, plain};

/// Height of the bar along the bottom.
pub(crate) const STATUS_H: f32 = 24.0;

/// What the status bar says beside the knobs.
#[derive(Clone, Copy)]
pub(crate) struct Hints<'a> {
    pub(crate) left: [&'a str; 2],
    pub(crate) right: [&'a str; 2],
    pub(crate) now_s: f64,
}

/// The bar along the bottom: what the knobs do, the timer, the air temperature, the time,
/// and the way to the messages when there are any.
pub(crate) fn status(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, hints: Hints<'_>) {
    ui.canvas.layer(LayerId::Background);
    ui.canvas.fill(area, BAR);
    ui.canvas.layer(LayerId::Annunciation);
    let y = area.centre().y;
    knob_hint(ui, pt(area.x + 8.0, y), Align::Left, hints.left);
    knob_hint(ui, pt(area.right() - 8.0, y), Align::Right, hints.right);
    let air = fields::value(suite, DataField::Flight(FlightField::AirTemperature));
    let clock = fields::clock(suite);
    let label = bold(9.5, Theme::LABEL);
    let white = plain(10.5, Theme::WHITE);
    let probe = Rect::centred(pt(area.x + area.w * 0.42, y), 76.0, area.h - 4.0);
    if suite.sensed.air.is_some_and(|air| air.oat_c.is_some()) {
        let text = format!(" {}{}", air.text, air.unit);
        let runs = [(label, "OAT"), (white, text.as_str())];
        ui.canvas.runs(probe.centre(), Align::Centre, &runs);
    } else {
        super::super::pfd::crossed(ui, probe, "OAT");
    }
    let runs = [
        (label, clock.label),
        (white, " "),
        (white, clock.text.as_str()),
    ];
    let at = pt(area.x + area.w * 0.515, y);
    ui.canvas.runs(at, Align::Centre, &runs);
    let elapsed = duration(suite.timers.user.elapsed_s);
    let timer = Rect::centred(pt(area.x + area.w * 0.32, y), 100.0, area.h);
    ui.canvas.runs(
        timer.centre(),
        Align::Centre,
        &[(label, "TMR "), (bold(10.5, Theme::CYAN), &elapsed)],
    );
    ui.hit(timer.inset(-6.0), Act::Open(Popup::Timer));
    let messages = &suite.alerts.messages;
    let unseen = messages.iter().any(|message| !message.seen);
    let button = Rect::new(area.x + area.w * 0.64, area.y, 104.0, area.h);
    let lit = !unseen || flash(hints.now_s);
    let colour = match (messages.is_empty(), unseen) {
        (true, _) => Theme::DISABLED,
        (false, true) => Theme::YELLOW,
        (false, false) => Theme::LABEL,
    };
    if lit {
        ui.canvas
            .text(button.centre(), bold(10.5, colour), "Messages");
    }
    if !messages.is_empty() {
        ui.hit(button.inset(-6.0), Act::Open(Popup::Messages));
    }
}

/// The two rings of a knob: inner, then outer.
fn knob_hint(ui: &mut Ui<'_, '_, Act>, at: Point, align: Align, [inner, outer]: [&str; 2]) {
    let white = bold(10.0, Theme::WHITE);
    let widths = [ui.canvas.width(white, inner), ui.canvas.width(white, outer)];
    let gap = 22.0;
    let [first, second] = widths;
    let start = match align {
        Align::Right => at.x - first - second - gap,
        _ => at.x,
    };
    ui.canvas.text(pt(start, at.y), white.left(), inner);
    let middle = pt(start + first + gap / 2.0, at.y);
    ui.canvas.ring(middle, 6.0, 1.5, Theme::CYAN);
    ui.canvas.disc(middle, 2.5, Theme::CYAN);
    ui.canvas
        .text(pt(start + first + gap, at.y), white.left(), outer);
}
