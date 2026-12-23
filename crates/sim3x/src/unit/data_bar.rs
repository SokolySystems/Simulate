//! The bar along the top: radios, transponder and data fields.

use sim_glass::{Align, ButtonLook, LayerId, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::TunerId;
use sim3x_avionics::suite::radios::{TransponderMode, Tuner, written};

use super::act::{Act, Entry, Popup};
use super::fields;
use super::style::{BAR, bold, narrow, plain};

/// Height of the bar.
pub(crate) const HEIGHT: f32 = 60.0;
/// Width of a radio.
const RADIO_W: f32 = 238.0;

/// What the bar needs besides the avionics.
#[derive(Clone, Copy)]
pub(crate) struct BarLook<'a> {
    /// The screen is split.
    pub(crate) split: bool,
    /// Name of the station on a frequency, when the database has one.
    pub(crate) station: &'a dyn Fn(u32) -> Option<String>,
}

pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, look: BarLook<'_>) {
    ui.canvas.layer(LayerId::Background);
    ui.canvas.fill(area, BAR);
    ui.canvas.line(
        pt(area.x, area.bottom() - 1.0),
        pt(area.right(), area.bottom() - 1.0),
        2.0,
        Theme::RULE,
    );
    ui.canvas.layer(LayerId::Annunciation);
    let (body, corner) = area.split_left(area.w - 80.0);
    corner_button(ui, corner, look.split);
    let (first, rest) = body.split_left(RADIO_W);
    radio(ui, suite, 0, first.inset(2.0), look);
    let (transponder, rest) = rest.split_left(196.0);
    self::transponder(ui, suite, transponder.inset(2.0));
    let (middle, second) = rest.split_left(rest.w - RADIO_W);
    radio(ui, suite, 1, second.inset(2.0), look);
    let (mut middle, audio) = if suite.settings.data_bar.audio {
        middle.split_left(middle.w - 62.0)
    } else {
        (middle, Rect::new(0.0, 0.0, 0.0, 0.0))
    };
    if audio.w > 0.0 {
        let look = ButtonLook::default().sized(10.0);
        ui.button(
            audio.inset(3.0),
            "Audio\nPanel",
            look,
            Act::Open(Popup::Audio),
        );
    }
    if suite.settings.data_bar.timer {
        let (timer, others) = middle.split_left(86.0);
        middle = others;
        let elapsed = super::style::duration(suite.timers.user.elapsed_s);
        let look = ButtonLook::default().sized(11.0);
        ui.setting(
            timer.inset(3.0),
            "Timer",
            &elapsed,
            look,
            Act::Open(Popup::Timer),
        );
    }
    data_fields(ui, suite, middle);
}

fn data_fields(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let chosen = &suite.settings.data_bar.fields;
    // The bar shows as many of the chosen fields as it has room for.
    let count = chosen.len().min((area.w / 84.0) as usize).max(1);
    for (index, field) in chosen.iter().take(count).enumerate() {
        let cell = area.cell([count, 1], [index, 0], 0.0);
        ui.hit(cell, Act::Open(Popup::BarField(index)));
        let middle = cell.centre().x;
        ui.canvas.text(
            pt(middle, cell.y + 15.0),
            bold(11.0, Theme::WHITE),
            field.label(),
        );
        let shown = fields::value(suite, *field);
        ui.canvas.runs(
            pt(middle, cell.y + 38.0),
            Align::Centre,
            &[
                (bold(14.5, Theme::MAGENTA), &shown.text),
                (bold(8.5, Theme::MAGENTA), shown.unit),
            ],
        );
    }
}

/// The button that splits or joins the screen.
fn corner_button(ui: &mut Ui<'_, '_, Act>, area: Rect, split: bool) {
    let rect = area.inset(3.0);
    ui.button_body(rect, ButtonLook::default());
    let centre = pt(rect.centre().x, rect.y + 21.0);
    let glass = Rect::centred(centre, 34.0, 22.0);
    let light = sim_glass::Rgba8::rgb(166, 210, 226);
    ui.canvas.fill(glass, light);
    ui.canvas.frame(glass, 1.0, Theme::WHITE);
    let dark = sim_glass::Rgba8::rgb(18, 70, 96);
    if split {
        ui.canvas.line(
            pt(centre.x - 12.0, centre.y),
            pt(centre.x + 12.0, centre.y),
            2.5,
            dark,
        );
        arrowhead(ui, pt(centre.x - 14.0, centre.y), -1.0, dark);
        arrowhead(ui, pt(centre.x + 14.0, centre.y), 1.0, dark);
    } else {
        ui.canvas.line(
            pt(centre.x, glass.y + 2.0),
            pt(centre.x, glass.bottom() - 2.0),
            2.5,
            dark,
        );
    }
    let name = if split { "Full" } else { "Split" };
    ui.canvas.text(
        pt(rect.centre().x, rect.bottom() - 9.0),
        bold(10.0, Theme::WHITE),
        name,
    );
    ui.hit(area, Act::ToggleSplit);
}

fn arrowhead(ui: &mut Ui<'_, '_, Act>, tip: Point, toward: f32, colour: sim_glass::Rgba8) {
    let back = tip.x - toward * 7.0;
    ui.canvas
        .polygon(&[tip, pt(back, tip.y - 5.0), pt(back, tip.y + 5.0)], colour);
}

fn radio(ui: &mut Ui<'_, '_, Act>, suite: &Suite, index: u8, area: Rect, look: BarLook<'_>) {
    let Some(tuner) = suite.radios.com.get(usize::from(index)) else {
        return;
    };
    ui.canvas
        .rounded(area, 4.0, Some(Theme::PANEL), Some((1.5, Theme::EDGE)));
    let (active, standby) = area.split_left(area.w / 2.0);
    ui.canvas.line(
        pt(active.right(), area.y + 3.0),
        pt(active.right(), area.bottom() - 3.0),
        1.5,
        Theme::RULE,
    );
    let sending = flag(&suite.sensed.com_transmitting, index);
    let hearing = flag(&suite.sensed.com_receiving, index);
    let mark = match (sending, hearing) {
        (true, _) => " TX",
        (_, true) => " RX",
        _ => "",
    };
    let selected = suite.radios.audio.mic == index;
    let title = format!("COM {}", index + 1);
    let lit = if selected { Theme::WHITE } else { Theme::LABEL };
    ui.canvas.runs(
        pt(active.centre().x, area.y + 11.0),
        Align::Centre,
        &[
            (bold(10.5, lit), title.as_str()),
            (bold(9.0, Theme::GREEN), mark),
        ],
    );
    let monitored = if tuner.monitoring { "STBY MON" } else { "STBY" };
    ui.canvas.text(
        pt(standby.centre().x, area.y + 11.0),
        bold(10.5, Theme::WHITE),
        monitored,
    );
    let tuned = |tuner: &Tuner, khz: u32| written(khz, tuner.band);
    let sides = [
        (active, tuner.active_khz, Theme::GREEN),
        (standby, tuner.standby_khz, Theme::CYAN),
    ];
    for (side, khz, colour) in sides {
        ui.canvas.text(
            pt(side.centre().x, area.y + 29.0),
            bold(15.0, colour),
            &tuned(tuner, khz),
        );
        if let Some(name) = (look.station)(khz) {
            ui.canvas.text_within(
                pt(side.centre().x, area.bottom() - 9.0),
                narrow(8.5, Theme::WHITE),
                side.w - 8.0,
                &name,
            );
        }
    }
    let id = TunerId::Com(index);
    ui.hit(
        active,
        Act::Send(sim3x_avionics::Command::Radio(
            sim3x_avionics::command::RadioCommand::Swap(id),
        )),
    );
    ui.hit(standby, Act::Enter(Entry::Frequency(id)));
}

fn flag(flags: &[bool; 2], index: u8) -> bool {
    flags.get(usize::from(index)).copied().unwrap_or(false)
}

fn transponder(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let transponder = &suite.radios.transponder;
    ui.canvas
        .rounded(area, 4.0, Some(Theme::PANEL), Some((1.5, Theme::EDGE)));
    let (code, ident) = area.split_left(area.w - 66.0);
    ui.canvas.line(
        pt(code.right(), area.y + 3.0),
        pt(code.right(), area.bottom() - 3.0),
        1.5,
        Theme::RULE,
    );
    ui.canvas.text(
        pt(code.centre().x, area.y + 13.0),
        bold(10.5, Theme::WHITE),
        &transponder.flight_id,
    );
    let mode = match transponder.mode {
        TransponderMode::Standby => "SBY",
        TransponderMode::On => "ON",
        TransponderMode::Altitude => "ALT",
    };
    let colour = if transponder.mode == TransponderMode::Standby {
        Theme::WHITE
    } else {
        Theme::GREEN
    };
    ui.canvas.text(
        pt(code.x + 38.0, area.y + 36.0),
        bold(14.5, colour),
        &format!("{:04o}", transponder.code),
    );
    ui.canvas.text(
        pt(code.right() - 26.0, area.y + 36.0),
        bold(11.5, colour),
        mode,
    );
    ui.hit(code, Act::Enter(Entry::Code));
    let identing = transponder.ident_s > 0.0;
    let style = if identing { Theme::GREEN } else { Theme::WHITE };
    ui.canvas.text(
        pt(ident.centre().x, area.y + 22.0),
        bold(11.0, style),
        "IDENT",
    );
    let lamp = Rect::centred(pt(ident.centre().x, area.y + 39.0), 40.0, 5.0);
    ui.canvas
        .fill(lamp, if identing { Theme::GREEN } else { Theme::RULE });
    ui.hit(
        ident,
        Act::Send(sim3x_avionics::Command::Radio(
            sim3x_avionics::command::RadioCommand::Ident,
        )),
    );
}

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
/// and whether there are messages.
pub(crate) fn status(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, hints: Hints<'_>) {
    ui.canvas.layer(LayerId::Background);
    ui.canvas.fill(area, BAR);
    ui.canvas.layer(LayerId::Annunciation);
    let y = area.centre().y;
    knob_hint(ui, pt(area.x + 8.0, y), Align::Left, hints.left);
    knob_hint(ui, pt(area.right() - 8.0, y), Align::Right, hints.right);
    let elapsed = super::style::duration(suite.timers.user.elapsed_s);
    let air = fields::value(
        suite,
        sim3x_avionics::suite::settings::DataField::Flight(
            sim3x_avionics::suite::settings::FlightField::AirTemperature,
        ),
    );
    let clock = fields::clock(suite);
    let label = bold(9.5, Theme::LABEL);
    let white = plain(10.5, Theme::WHITE);
    let air_text = format!(" {}{}    ", air.text, air.unit);
    ui.canvas.runs(
        pt(area.x + area.w * 0.43, y),
        Align::Centre,
        &[
            (label, "TMR "),
            (white, &elapsed),
            (white, "    "),
            (label, "OAT"),
            (white, &air_text),
            (label, clock.label),
            (white, " "),
            (white, &clock.text),
        ],
    );
    let unseen = suite.alerts.messages.iter().any(|message| !message.seen);
    if suite.alerts.messages.is_empty() {
        return;
    }
    let button = Rect::new(area.x + area.w * 0.64, area.y, 104.0, area.h);
    let lit = !unseen || super::style::flash(hints.now_s);
    let colour = if unseen { Theme::YELLOW } else { Theme::LABEL };
    if lit {
        ui.canvas
            .text(button.centre(), bold(10.5, colour), "Messages");
    }
    ui.hit(button.inset(-6.0), Act::Open(Popup::Messages));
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
