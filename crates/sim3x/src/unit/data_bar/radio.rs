//! A radio on the bar.

use sim_glass::{Align, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::suite::radios::{Tuner, written};

use super::super::act::{Act, Entry};
use super::super::level::{Level, wedge};
use super::super::pad::radio_name;
use super::super::style::{bold, narrow};
use super::{BarLook, halves};

/// What a radio wears beside its two frequencies.
struct Dress<'a> {
    /// Marks left and right of its name.
    marks: [&'a str; 2],
    /// A mark right of `STBY`.
    monitored: &'a str,
    /// Colour of the active frequency.
    active: Rgba8,
    /// Size of the name and of the figures.
    sizes: [f32; 2],
    /// What is wrong with it.
    fault: Option<&'a str>,
}

/// A communication radio.
pub(super) fn com(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    index: u8,
    area: Rect,
    look: BarLook<'_>,
) {
    let Some(tuner) = suite.radios.com.get(usize::from(index)) else {
        return;
    };
    let on = |flags: &[bool; 2]| flags.get(usize::from(index)).copied().unwrap_or(false);
    let sending = on(&suite.sensed.com_transmitting);
    let hearing = on(&suite.sensed.com_receiving);
    let faults = suite.sensed.units.com.get(usize::from(index));
    let dress = Dress {
        marks: [
            if sending { "TX" } else { "" },
            match (tuner.squelch_open, hearing) {
                (true, true) => "SQ RX",
                (true, false) => "SQ",
                (false, true) => "RX",
                (false, false) => "",
            },
        ],
        monitored: if tuner.monitoring { "M" } else { "" },
        active: if suite.radios.audio.keys(index) {
            Theme::GREEN
        } else {
            Theme::WHITE
        },
        sizes: [10.5, 15.0],
        fault: faults.copied().flatten().map(|fault| fault.message()),
    };
    let active = radio(ui, tuner, TunerId::Com(index), area, look, &dress);
    if suite.settings.data_bar.com_volume && look.volumes.shows(index) {
        let level = Level::Com(index);
        let plate = active.inset(1.5);
        ui.canvas.fill(plate, Theme::PANEL);
        let white = bold(10.0, Theme::WHITE);
        ui.canvas
            .text(pt(plate.centre().x, plate.y + 9.0), white, &level.name());
        let track = Rect::new(plate.x + 4.0, plate.y + 19.0, plate.w - 8.0, 32.0);
        wedge(ui, track, level.now(suite));
        let shown = level.percent(suite);
        ui.canvas
            .text(pt(track.x + 2.0, track.y + 6.0), white.left(), &shown);
        let at = pt(track.right() - 2.0, track.bottom() - 7.0);
        ui.canvas.text(at, white.right(), "VOL");
    }
}

/// A navigation receiver.
pub(super) fn nav(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    index: u8,
    area: Rect,
    look: BarLook<'_>,
) {
    let place = usize::from(index);
    let Some(tuner) = suite.radios.nav.get(place) else {
        return;
    };
    let identified = suite.radios.audio.nav_heard.get(place).copied();
    let faults = suite.sensed.units.nav.get(place);
    let dress = Dress {
        marks: [
            "",
            if identified.unwrap_or(false) {
                "ID"
            } else {
                ""
            },
        ],
        monitored: "",
        active: Theme::WHITE,
        sizes: [9.5, 12.0],
        fault: faults.copied().flatten().map(|fault| fault.message()),
    };
    radio(ui, tuner, TunerId::Nav(index), area, look, &dress);
}

/// The active frequency, which is pressed to exchange the two, and the standby, which is
/// pressed to tune it. Returns where the active one stands.
fn radio(
    ui: &mut Ui<'_, '_, Act>,
    tuner: &Tuner,
    id: TunerId,
    area: Rect,
    look: BarLook<'_>,
    dress: &Dress<'_>,
) -> Rect {
    let [active, standby] = halves(ui, area, area.w / 2.0);
    let [name, figures] = dress.sizes;
    let white = bold(name, Theme::WHITE);
    let green = bold(9.0, Theme::GREEN);
    let y = area.y + 11.0;
    let [left, right] = dress.marks;
    // The name makes room for what stands at its right.
    let marked = ui.canvas.width(green, right);
    let named = ui.canvas.width(white, &radio_name(id));
    let free = (active.w - named) / 2.0 - marked - 6.0;
    let shift = (-free).max(0.0);
    let middle = pt(active.centre().x - shift, y);
    ui.canvas.text(middle, white, &radio_name(id));
    ui.canvas.text(pt(active.x + 5.0, y), green.left(), left);
    ui.canvas
        .text(pt(active.right() - 4.0, y), green.right(), right);
    let monitored = [(white, "STBY"), (green, " "), (green, dress.monitored)];
    let shown = monitored.get(..if dress.monitored.is_empty() { 1 } else { 3 });
    ui.canvas.runs(
        pt(standby.centre().x, y),
        Align::Centre,
        shown.unwrap_or_default(),
    );
    let sides = [
        (active, tuner.active_khz, dress.active),
        (standby, tuner.standby_khz, Theme::CYAN),
    ];
    for (side, khz, colour) in sides {
        let style = bold(figures, colour);
        let at = pt(side.centre().x, area.y + 29.0);
        ui.canvas.text(at, style, &written(khz, tuner.band));
        if let (Some(name), None) = ((look.station)(khz), dress.fault) {
            let at = pt(side.centre().x, area.bottom() - 9.0);
            let style = narrow(8.5, Theme::WHITE);
            ui.canvas.text_within(at, style, side.w - 8.0, &name);
        }
    }
    if let Some(fault) = dress.fault {
        let plate = Rect::new(area.x + 2.0, area.bottom() - 16.0, area.w - 4.0, 14.0);
        ui.canvas.fill(plate, Theme::BLACK);
        let style = bold(10.0, Theme::YELLOW);
        ui.canvas
            .text_within(plate.centre(), style, plate.w - 6.0, fault);
    }
    ui.hit(active, Act::Send(Command::Radio(RadioCommand::Swap(id))));
    ui.hit(standby, Act::Enter(Entry::Frequency(id)));
    active
}
