//! Volumes: sliders a finger moves, and the knobs that work them.

use sim_glass::{ButtonLook, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::suite::radios::Tuner;

use super::act::{Act, Dragging, Entry, Pad, Popup, RadioWindow};
use super::input::KnobJob;
use super::style::bold;
use super::{DisplayUnit, View, popup};

/// A volume that can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Level {
    /// Of a communication radio.
    Com(u8),
    /// Of the intercom: for the pilot, the copilot, the passengers.
    Intercom(u8),
}

/// What a click of the knob or a press beside the slider changes, in hundredths.
const STEP: i32 = 5;

impl Level {
    /// Whose volume it is.
    pub(crate) fn name(self) -> String {
        match self {
            Self::Com(index) => format!("COM {}", index + 1),
            Self::Intercom(0) => "Pilot".to_owned(),
            Self::Intercom(1) => "Copilot".to_owned(),
            Self::Intercom(_) => "Passengers".to_owned(),
        }
    }

    /// The volume now, zero to one.
    pub(crate) fn now(self, suite: &Suite) -> f32 {
        let radios = &suite.radios;
        let now = match self {
            Self::Com(index) => {
                let tuner = radios.com.get(usize::from(index));
                tuner.map(|tuner| tuner.volume)
            }
            Self::Intercom(who) => {
                let volumes = &radios.audio.intercom_volume;
                volumes.get(usize::from(who)).copied()
            }
        };
        now.unwrap_or(0.0)
    }

    /// The volume now as it is read.
    pub(crate) fn percent(self, suite: &Suite) -> String {
        format!("{:.0}%", self.now(suite) * 100.0)
    }

    /// Asks for `hundredths` of the full volume.
    fn to(self, hundredths: i32) -> Command {
        let volume = hundredths.clamp(0, 100) as f32 / 100.0;
        Command::Radio(match self {
            Self::Com(index) => RadioCommand::Volume(TunerId::Com(index), volume),
            Self::Intercom(who) => RadioCommand::Intercom(who, volume),
        })
    }

    /// Asks for the volume `clicks` of a knob away.
    pub(crate) fn turned(self, suite: &Suite, clicks: i32) -> Command {
        let now = (self.now(suite) * 100.0).round() as i32;
        self.to(now + clicks * STEP)
    }

    /// Asks for the volume at `x` of a slider that fills `track`.
    pub(super) fn slid(self, track: Rect, x: f32) -> Command {
        self.to(((x - track.x) / track.w * 100.0).round() as i32)
    }
}

/// The wedge that shows a volume between nothing at its left and all at its right.
pub(crate) fn wedge(ui: &mut Ui<'_, '_, Act>, area: Rect, volume: f32) {
    let tip = pt(area.x, area.bottom());
    let shape = [
        tip,
        pt(area.right(), area.y),
        pt(area.right(), area.bottom()),
    ];
    ui.canvas.polygon(&shape, Theme::RULE);
    let x = area.x + area.w * volume;
    let filled = [
        tip,
        pt(x, area.bottom() - area.h * volume),
        pt(x, area.bottom()),
    ];
    ui.canvas.polygon(&filled, Theme::GREEN);
}

/// A wedge a finger slides over, with its volume and `label`.
fn wedge_slider(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, level: Level, label: &str) {
    ui.canvas
        .rounded(area, 4.0, Some(Theme::PANEL), Some((2.0, Theme::CYAN)));
    let track = area.inset(5.0);
    wedge(ui, track, level.now(view.suite));
    let white = bold(11.0, Theme::WHITE);
    let shown = level.percent(view.suite);
    ui.canvas
        .text(pt(track.x + 4.0, track.y + 9.0), white.left(), &shown);
    let at = pt(track.right() - 5.0, track.bottom() - 9.0);
    ui.canvas.text(at, white.right(), label);
    ui.hit(track, Act::Slide(level));
}

/// The slider in the middle of its window, between a button for less and one for more.
pub(super) fn slider(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, level: Level) {
    let suite = view.suite;
    let (less, rest) = area.split_left(62.0);
    let (frame, more) = rest.split_left(rest.w - 62.0);
    for (button, clicks) in [(less.inset(4.0), -1), (more.inset(4.0), 1)] {
        let act = Act::Send(level.turned(suite, clicks));
        ui.button(button, "", ButtonLook::default(), act);
        let middle = button.centre();
        let across = Rect::centred(middle, 18.0, 4.0);
        ui.canvas.fill(across, Theme::WHITE);
        if clicks > 0 {
            ui.canvas
                .fill(Rect::centred(middle, 4.0, 18.0), Theme::WHITE);
        }
    }
    let frame = frame.inset(4.0);
    ui.canvas.fill(frame, Theme::PANEL);
    ui.canvas.frame(frame, 2.0, Theme::CYAN);
    let track = Rect::new(frame.x + 14.0, frame.y, frame.w - 28.0, frame.h);
    let line = Rect::centred(track.centre(), track.w, 8.0);
    ui.canvas.fill(line, Theme::LABEL);
    let x = track.x + track.w * level.now(suite);
    let thumb = Rect::centred(pt(x, track.centre().y), 14.0, 34.0);
    ui.canvas.rounded(thumb, 6.0, Some(Theme::GREEN), None);
    ui.hit(track, Act::Slide(level));
}

/// The radio tuned on the window on top.
fn tuning(popups: &[Popup]) -> Option<TunerId> {
    match popups.last() {
        Some(Popup::Pad(Pad {
            entry: Entry::Frequency(id),
            ..
        })) => Some(*id),
        _ => None,
    }
}

/// The audio panel's window, or one of its own, is on top.
fn at_audio(popups: &[Popup]) -> bool {
    matches!(
        popups.last(),
        Some(Popup::Audio | Popup::Radio(RadioWindow::MoreRadios | RadioWindow::MoreIntercom))
    )
}

impl DisplayUnit {
    /// The volume or tuning a knob works because of the window on top. `beside` is the
    /// knob on the side of the instruments, which has other work without that window.
    pub(super) fn radio_job(&self, beside: bool, suite: &Suite) -> Option<KnobJob> {
        let popups = &self.state.popups;
        let bar = &suite.settings.data_bar;
        if let (Some(Popup::Radio(RadioWindow::Volume(level))), false) = (popups.last(), beside) {
            return Some(KnobJob::Volume(*level));
        }
        if !beside {
            return None;
        }
        if at_audio(popups) && bar.audio_shortcut {
            return Some(KnobJob::Intercom);
        }
        match tuning(popups)? {
            TunerId::Com(index) if bar.com_shortcut => Some(KnobJob::Com(index)),
            // Both knobs tune when the window is the only thing on the screen to work.
            _ => (!self.state.split).then_some(KnobJob::Page),
        }
    }

    /// Does what turning a knob does to a volume; `false` when it works none.
    pub(super) fn turn_level(
        job: KnobJob,
        inner: bool,
        clicks: i32,
        suite: &Suite,
        out: &mut Vec<Command>,
    ) -> bool {
        let level = match job {
            KnobJob::Volume(level) => level,
            KnobJob::Com(index) => Level::Com(index),
            KnobJob::Intercom => Level::Intercom(u8::from(!inner)),
            _ => return false,
        };
        out.push(level.turned(suite, clicks));
        true
    }

    /// Sets the volume whose slider the finger at `at` came down on.
    pub(super) fn slide(&self, at: Point, out: &mut Vec<Command>) {
        if let Dragging::Level(level, track) = self.dragging {
            out.push(level.slid(track, at.x));
        }
    }

    /// Does what pressing a knob that works a volume does; `false` when it works none.
    pub(super) fn press_level(
        &mut self,
        knob: KnobJob,
        suite: &Suite,
        out: &mut Vec<Command>,
    ) -> bool {
        match knob {
            KnobJob::Volume(_) => self.state.close(),
            KnobJob::Com(index) => {
                if let Some(tuner) = suite.radios.com.get(usize::from(index)) {
                    out.push(squelch(index, tuner));
                }
            }
            // The intercom is the only sound this aircraft's panel has a volume for.
            KnobJob::Intercom => {}
            _ => return false,
        }
        true
    }
}

/// Turns the automatic squelch of a radio off, or on again.
pub(super) const fn squelch(index: u8, tuner: &Tuner) -> Command {
    let id = TunerId::Com(index);
    Command::Radio(RadioCommand::Squelch(id, !tuner.squelch_open))
}

/// Whether a panel for the free knob stands beside the window on top.
pub(super) fn has_shortcut(view: &View<'_>) -> bool {
    let popups = &view.state.popups;
    let bar = &view.suite.settings.data_bar;
    let com = matches!(tuning(popups), Some(TunerId::Com(_)));
    (com && bar.com_shortcut) || (at_audio(popups) && bar.audio_shortcut)
}

/// The panel for the free knob, at the foot of the half without the window.
pub(super) fn shortcut(ui: &mut Ui<'_, '_, Act>, view: &View<'_>) {
    let window = popup::area(view);
    let left = super::eis::WIDTH;
    let x = if window.x > left {
        left
    } else {
        left + window.w
    };
    let half = Rect::new(x, window.y, window.w, window.h);
    let (_, foot) = half.split_bottom(118.0);
    let panel = Rect::centred(foot.centre(), 420.0, 106.0);
    let popups = &view.state.popups;
    if let Some(TunerId::Com(index)) = tuning(popups) {
        let level = Level::Com(index);
        let inside = ui.window(panel, &level.name(), Some(Act::Nothing));
        let (slider, button) = inside.split_left(inside.w - 116.0);
        wedge_slider(ui, view, slider.inset(3.0), level, "VOL");
        if let Some(tuner) = view.suite.radios.com.get(usize::from(index)) {
            let look = ButtonLook::default().sized(12.0);
            let act = Act::Send(squelch(index, tuner));
            ui.toggle(button.inset(3.0), "Squelch", tuner.squelch_open, look, act);
        }
        return;
    }
    let inside = ui.window(panel, "Intercom Volume", Some(Act::Nothing));
    for (index, label) in [(0_u8, "PILOT"), (1, "COPILOT")] {
        let cell = inside.cell([2, 1], [usize::from(index), 0], 6.0);
        wedge_slider(ui, view, cell.inset(3.0), Level::Intercom(index), label);
    }
}

/// How long a volume that changed stays on the bar, seconds.
const SHOWN_S: f64 = 3.0;

/// Watches the volumes of the communication radios for the bar.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct VolumeWatch {
    last: [Option<f32>; 2],
    until_s: [Option<f64>; 2],
}

impl VolumeWatch {
    /// Looks at the volumes again at `now_s`.
    pub(super) fn follow(&mut self, suite: &Suite, now_s: f64) {
        let kept = self.last.iter_mut().zip(&mut self.until_s);
        for ((last, until), tuner) in kept.zip(&suite.radios.com) {
            if last.is_some_and(|last| last != tuner.volume) {
                *until = Some(now_s + SHOWN_S);
            }
            *last = Some(tuner.volume);
            *until = until.filter(|until| now_s < *until);
        }
    }

    /// Whether the volume of radio `index` has just changed.
    pub(super) fn shows(&self, index: u8) -> bool {
        let until = self.until_s.get(usize::from(index));
        until.is_some_and(Option::is_some)
    }
}

/// What the rings of a knob that works a volume do.
pub(super) const fn hint(job: KnobJob) -> Option<[&'static str; 2]> {
    match job {
        KnobJob::Volume(_) => Some(["Set Volume", ""]),
        KnobJob::Com(_) => Some(["Set Volume / Push Squelch", ""]),
        KnobJob::Intercom => Some(["Pilot Volume", "Copilot Volume"]),
        _ => None,
    }
}
