//! The audio panel on the bar: which radio is talked on, and which are heard.

use sim_glass::{Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::suite::radios::{AudioPanel, Isolation};

use super::super::act::{Act, Popup};
use super::super::style::bold;
use super::divide;

/// How much of the panel is on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// The way to its window, and both selections to be changed.
    Normal,
    /// Both selections, only to be read.
    Minimized,
    /// Only the way to its window.
    Plain,
}

impl Format {
    /// The format that was set up, or the largest `free` pixels hold.
    pub(super) fn fitting(minimized: bool, free: f32) -> Self {
        let first = if minimized {
            Self::Minimized
        } else {
            Self::Normal
        };
        [first, Self::Minimized]
            .into_iter()
            .find(|format| format.width() <= free)
            .unwrap_or(Self::Plain)
    }

    pub(super) const fn width(self) -> f32 {
        match self {
            Self::Normal => 154.0,
            Self::Minimized => 104.0,
            Self::Plain => 50.0,
        }
    }
}

/// Draws the box.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect, format: Format) {
    let audio = &suite.radios.audio;
    ui.canvas
        .rounded(area, 4.0, Some(Theme::PANEL), Some((1.5, Theme::EDGE)));
    let isolated = match audio.isolation {
        Isolation::None => None,
        Isolation::Pilot => Some("PILOT"),
        Isolation::Crew => Some("CREW"),
    };
    let open = Act::Open(Popup::Audio);
    let selections = match format {
        Format::Plain => {
            label(ui, area, isolated);
            ui.hit(area, open);
            return;
        }
        Format::Normal => {
            let (left, rest) = area.split_left(50.0);
            label(ui, left, isolated);
            ui.hit(left, open);
            divide(ui, rest);
            rest
        }
        Format::Minimized => area,
    };
    let (mic, com) = selections.split_left(selections.w / 2.0);
    divide(ui, com);
    selected(ui, audio, mic, com);
    if format == Format::Normal {
        ui.hit(mic, Act::Send(Command::Radio(other_mic(audio))));
        if let Some(listen) = other_heard(audio) {
            ui.hit(com, Act::Send(Command::Radio(listen)));
        }
        return;
    }
    if let Some(isolated) = isolated {
        let at = pt(selections.centre().x, area.bottom() - 6.0);
        ui.canvas.text(at, bold(8.0, Theme::GREEN), isolated);
    }
    ui.hit(area, Act::Open(Popup::Audio));
}

/// `Audio`, with who is kept off the intercom beneath it.
fn label(ui: &mut Ui<'_, '_, Act>, area: Rect, isolated: Option<&str>) {
    let middle = area.centre();
    let lift = if isolated.is_some() { 9.0 } else { 0.0 };
    let white = bold(11.0, Theme::WHITE);
    ui.canvas
        .text(pt(middle.x, middle.y - lift), white, "Audio");
    if let Some(isolated) = isolated {
        let green = bold(10.0, Theme::GREEN);
        ui.canvas
            .text_within(pt(middle.x, middle.y + 9.0), green, area.w - 6.0, isolated);
    }
}

/// The radio talked on and the radios heard.
fn selected(ui: &mut Ui<'_, '_, Act>, audio: &AudioPanel, mic: Rect, com: Rect) {
    for (cell, name) in [(mic, "MIC"), (com, "COM")] {
        let at = pt(cell.centre().x, cell.y + 12.0);
        ui.canvas.text(at, bold(10.5, Theme::WHITE), name);
    }
    let y = mic.y + 35.0;
    if audio.split {
        let green = bold(11.0, Theme::GREEN);
        ui.canvas.text(pt(mic.centre().x, y), green, "Split");
        ui.canvas.text(pt(com.centre().x, y), green, "1 / 2");
        return;
    }
    let at = |cell: Rect, index: u8| {
        let toward = if index == 0 { -1.0 } else { 1.0 };
        pt(cell.centre().x + toward * 11.0, y)
    };
    arrow(ui, at(mic, audio.mic), audio.mic);
    for (index, heard) in (0_u8..).zip(audio.com_heard) {
        if heard {
            arrow(ui, at(com, index), index);
        }
    }
}

/// A radio's number on an arrow toward its end of the bar.
fn arrow(ui: &mut Ui<'_, '_, Act>, at: Point, index: u8) {
    let toward = if index == 0 { -1.0 } else { 1.0 };
    let shape = [
        pt(at.x + toward * 10.0, at.y),
        pt(at.x - toward * 9.0, at.y - 11.0),
        pt(at.x - toward * 9.0, at.y + 11.0),
    ];
    ui.canvas.polygon(&shape, Theme::GREEN);
    let number = pt(at.x - toward * 4.0, at.y);
    let style = bold(10.0, Theme::BLACK);
    ui.canvas.text(number, style, &(index + 1).to_string());
}

/// Talks on the other radio.
const fn other_mic(audio: &AudioPanel) -> RadioCommand {
    RadioCommand::Microphone(if audio.mic == 0 { 1 } else { 0 })
}

/// Listens to the radio that is not talked on, or no longer; in a split each pilot has a
/// radio of their own.
fn other_heard(audio: &AudioPanel) -> Option<RadioCommand> {
    let other = u8::from(audio.mic == 0);
    let heard = audio.com_heard.get(usize::from(other)).copied()?;
    (!audio.split).then_some(RadioCommand::Hear(TunerId::Com(other), !heard))
}
