//! The bar along the top: radios, audio panel, transponder and data fields.

mod audio;
mod radio;
mod status;
mod transponder;

pub(crate) use status::{Hints, STATUS_H, status};

use sim_glass::{Align, ButtonLook, LayerId, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::settings::{BAR_FIELDS, Side};

use super::act::{Act, Popup};
use super::fields;
use super::level::VolumeWatch;
use super::state::instruments_left;
use super::style::{BAR, bold};
use audio::Format;

/// Height of the bar.
pub(crate) const HEIGHT: f32 = 60.0;
/// Width of a communication radio.
const COM_W: f32 = 206.0;
/// Width of a navigation receiver.
const NAV_W: f32 = 124.0;
/// Width of the transponder.
const TRANSPONDER_W: f32 = 168.0;
/// Width of the button that splits the screen.
const MODE_W: f32 = 62.0;
/// Width of the timer's button.
const TIMER_W: f32 = 72.0;
/// Width a field has when there is room.
const FIELD_W: f32 = 84.0;
/// Width it can do with.
const NARROW_FIELD_W: f32 = 58.0;

/// What the bar needs besides the avionics.
#[derive(Clone, Copy)]
pub(crate) struct BarLook<'a> {
    /// The screen is split.
    pub(crate) split: bool,
    /// Name of the station on a frequency, when the database has one.
    pub(crate) station: &'a dyn Fn(u32) -> Option<String>,
    /// The volumes that changed lately.
    pub(crate) volumes: VolumeWatch,
}

/// Cuts pieces off both ends of the bar.
struct Room(Rect);

impl Room {
    fn take(&mut self, side: Side, width: f32) -> Rect {
        let (piece, rest) = match side {
            Side::Left => self.0.split_left(width),
            Side::Right => {
                let (rest, piece) = self.0.split_left(self.0.w - width);
                (piece, rest)
            }
        };
        self.0 = rest;
        piece
    }
}

/// How many fields are asked for: as many as there are, and no more than was set up.
fn asked(suite: &Suite) -> u8 {
    let setup = &suite.settings.data_bar;
    let there = u8::try_from(setup.fields.len()).unwrap_or(BAR_FIELDS);
    setup.most_fields.min(there).min(BAR_FIELDS)
}

/// How many navigation receivers, and how much of the audio panel, `free` pixels hold.
/// The panel gets smaller before a receiver goes: its window has all of it.
fn shares(minimized: bool, free: f32) -> (u8, Format) {
    [2_u8, 1]
        .into_iter()
        .find_map(|receivers| {
            let left = free - f32::from(receivers) * NAV_W;
            let format = Format::fitting(minimized, left);
            (format.width() <= left).then_some((receivers, format))
        })
        .unwrap_or((0, Format::fitting(minimized, free)))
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
    let setup = &suite.settings.data_bar;
    let mut room = Room(area);
    // The button stands on the side of the page it brings and takes away.
    let page_side = if instruments_left(suite) {
        Side::Right
    } else {
        Side::Left
    };
    let corner = room.take(setup.mode_side.unwrap_or(page_side), MODE_W);
    corner_button(ui, corner, look.split);
    let first = room.take(Side::Left, COM_W);
    radio::com(ui, suite, 0, first.inset(2.0), look);
    let second = room.take(Side::Right, COM_W);
    radio::com(ui, suite, 1, second.inset(2.0), look);

    let timer = setup.timer.map_or(0.0, |_| TIMER_W);
    let fields = f32::from(asked(suite)) * NARROW_FIELD_W;
    let free = room.0.w - TRANSPONDER_W - timer - fields;
    let (receivers, format) = shares(setup.audio_minimized, free);
    let panel = room.take(setup.audio_side, format.width());
    audio::draw(ui, suite, panel.inset(2.0), format);
    let place = room.take(setup.transponder_side, TRANSPONDER_W);
    transponder::draw(ui, suite, place.inset(2.0));
    if let Some(side) = setup.timer {
        let place = room.take(side, TIMER_W);
        let elapsed = super::style::duration(suite.timers.user.elapsed_s);
        let look = ButtonLook::default().sized(11.0);
        let act = Act::Open(Popup::Timer);
        ui.setting(place.inset(3.0), "Timer", &elapsed, look, act);
    }
    for index in 0..receivers {
        let side = if index == 0 { Side::Left } else { Side::Right };
        let place = room.take(side, NAV_W);
        radio::nav(ui, suite, index, place.inset(2.0), look);
    }
    data_fields(ui, suite, room.0);
}

fn data_fields(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let chosen = &suite.settings.data_bar.fields;
    let count = usize::from(asked(suite)).min((area.w / NARROW_FIELD_W) as usize);
    if count == 0 {
        return;
    }
    let tight = area.w / (count as f32) < FIELD_W - 8.0;
    let [size, unit] = if tight { [11.5, 7.0] } else { [14.5, 8.5] };
    for (index, field) in chosen.iter().take(count).enumerate() {
        let cell = area.cell([count, 1], [index, 0], 0.0);
        ui.hit(cell, Act::Open(Popup::BarField(index)));
        let middle = cell.centre().x;
        ui.canvas.text_within(
            pt(middle, cell.y + 15.0),
            bold(11.0, Theme::WHITE),
            cell.w - 4.0,
            field.label(),
        );
        let shown = fields::value(suite, *field);
        ui.canvas.runs(
            pt(middle, cell.y + 38.0),
            Align::Centre,
            &[
                (bold(size, Theme::MAGENTA), &shown.text),
                (bold(unit, Theme::MAGENTA), shown.unit),
            ],
        );
    }
}

/// A box of the bar, split `at` pixels from its left in two that do things of their own.
fn halves(ui: &mut Ui<'_, '_, Act>, area: Rect, at: f32) -> [Rect; 2] {
    ui.canvas
        .rounded(area, 4.0, Some(Theme::PANEL), Some((1.5, Theme::EDGE)));
    let (left, right) = area.split_left(at);
    divide(ui, right);
    [left, right]
}

/// The line between what is left of `area` and `area`.
fn divide(ui: &mut Ui<'_, '_, Act>, area: Rect) {
    let [top, bottom] = [area.y + 3.0, area.bottom() - 3.0].map(|y| pt(area.x, y));
    ui.canvas.line(top, bottom, 1.5, Theme::RULE);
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
