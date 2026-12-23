//! The options of the flight instruments, the timer, the messages and the choice of a
//! data field.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{AlertCommand, Command, NavCommand, Setting};
use sim3x_avionics::suite::nav::{BearingSource, NavSource};
use sim3x_avionics::suite::settings::{DataField, Inset, PfdSetup};
use sim3x_avionics::suite::timers::TimerCommand;

use super::super::View;
use super::super::act::{Act, Choices, Entry, ListId, Popup, Setup};
use super::super::fields;
use super::super::forms::{self, Row, Tile};
use super::super::style::{bold, duration, plain};

/// A choice among the values of a setting of the flight display.
pub(super) fn pfd_choice<T: Copy + PartialEq>(
    setup: PfdSetup,
    name: &str,
    now: T,
    values: &[(&str, T)],
    put: impl Fn(&mut PfdSetup, T),
) -> Row {
    let chosen = values.iter().position(|(_, value)| *value == now);
    let options = values
        .iter()
        .map(|(label, value)| {
            let mut changed = setup;
            put(&mut changed, *value);
            let act = Act::SendClose(Command::Set(Setting::Pfd(changed)));
            ((*label).to_owned(), act)
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}

const INSETS: [(&str, Inset); 6] = [
    ("Off", Inset::Off),
    ("Map", Inset::Map),
    ("Traffic", Inset::Traffic),
    ("Flight Plan", Inset::FlightPlan),
    ("Nearest Airports", Inset::NearestAirports),
    ("G Meter", Inset::GMeter),
];

fn bearing(name: &str, index: u8, now: BearingSource) -> Row {
    let sources = [
        ("Off", BearingSource::Off),
        ("GPS", BearingSource::Gps),
        ("VLOC 1", BearingSource::Vloc(0)),
        ("VLOC 2", BearingSource::Vloc(1)),
        ("Best Airport", BearingSource::BestAirport),
        ("Nearest Airport", BearingSource::NearestAirport),
    ];
    let chosen = sources.iter().position(|(_, source)| *source == now);
    let options = sources
        .iter()
        .map(|(label, source)| {
            let command = Command::Nav(NavCommand::Bearing(index, *source));
            ((*label).to_owned(), Act::SendClose(command))
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}

/// What the course needle follows.
fn course_source(now: NavSource) -> Row {
    let sources = [
        ("GPS", NavSource::Gps),
        ("VLOC1", NavSource::Vloc(0)),
        ("VLOC2", NavSource::Vloc(1)),
    ];
    let chosen = sources.iter().position(|(_, source)| *source == now);
    let options = sources.map(|(label, source)| {
        let command = Command::Nav(NavCommand::Source(source));
        (label.to_owned(), Act::SendClose(command))
    });
    Row::choice("CDI Source", chosen.unwrap_or(0), options.to_vec())
}

/// The options of the flight instruments.
pub(super) fn pfd(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "PFD Options", Some(Act::Nothing));
    let suite = view.suite;
    let setup = suite.settings.pfd;
    let [left, right] = setup.insets;
    let [first, second] = suite.nav.bearing_sources;
    let minimums = suite
        .selections
        .minimums_ft
        .map_or_else(|| "Set...".to_owned(), |ft| format!("{ft:.0} FT"));
    let running = suite.timers.user.running;
    let toggle = if running {
        TimerCommand::Stop
    } else {
        TimerCommand::Start
    };
    let timer = format!(
        "{} {}",
        if running { "Stop" } else { "Start" },
        duration(suite.timers.user.elapsed_s)
    );
    let rows = [
        pfd_choice(setup, "Left Inset Window", left, &INSETS, |s, inset| {
            s.insets = [inset, s.insets[1]];
        }),
        pfd_choice(setup, "Right Inset Window", right, &INSETS, |s, inset| {
            s.insets = [s.insets[0], inset];
        }),
        course_source(suite.nav.source),
        bearing("Bearing Pointer 1", 0, first),
        bearing("Bearing Pointer 2", 1, second),
        Row::Value("Timer".to_owned(), timer, Act::Send(Command::Timer(toggle))),
        Row::Value(
            "Reset Timer".to_owned(),
            "Reset".to_owned(),
            Act::Send(Command::Timer(TimerCommand::Reset)),
        ),
        Row::typed("Minimums", minimums, Entry::Minimums),
        Row::Button(
            "More Options...".to_owned(),
            Act::Instead(Popup::Setup(Setup::Pfd)),
        ),
    ];
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

/// The timer.
pub(super) fn timer(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Timer", Some(Act::Nothing));
    let timer = view.suite.timers.user;
    let (name, command) = if timer.running {
        ("Stop", TimerCommand::Stop)
    } else {
        ("Start", TimerCommand::Start)
    };
    let (run, reset) = inside.inset(5.0).split_left(inside.w * 0.62);
    let time = duration(timer.elapsed_s);
    let look = ButtonLook::default().sized(17.0);
    let act = Act::Send(Command::Timer(command));
    ui.setting(run.inset(3.0), name, &time, look, act);
    let act = Act::Send(Command::Timer(TimerCommand::Reset));
    ui.button(reset.inset(3.0), "Reset", look, act);
}

/// The messages, latest first.
pub(super) fn messages(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Messages", Some(Act::Nothing));
    let messages = &view.suite.alerts.messages;
    let clear = Act::Send(Command::Alert(AlertCommand::ClearMessages));
    let tiles = vec![Tile::new("Clear All", clear).enabled(!messages.is_empty())];
    let body = super::footer(ui, inside, tiles);
    if messages.is_empty() {
        forms::nothing(ui, body, "No Messages");
        return;
    }
    let place = (ListId::Popup, body, 40.0);
    let count = messages.len();
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        let Some(message) = messages.iter().rev().nth(index) else {
            return;
        };
        let ago = duration((view.suite.sensed.uptime_s - message.at_s).max(0.0));
        let y = cell.centre().y;
        let colour = if message.seen {
            Theme::WHITE
        } else {
            Theme::YELLOW
        };
        ui.canvas.text_within(
            pt(cell.x + 6.0, y),
            bold(12.0, colour).left(),
            cell.w - 90.0,
            &message.text,
        );
        ui.canvas.text(
            pt(cell.right() - 6.0, y),
            plain(11.0, Theme::LABEL).right(),
            &format!("-{ago}"),
        );
        let line = cell.bottom() - 1.0;
        ui.canvas
            .line(pt(cell.x, line), pt(cell.right(), line), 1.0, Theme::RULE);
    });
}

/// Every data field with its present value, to put one in the place that was pressed.
pub(super) fn fields(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Select Data Field", Some(Act::Nothing));
    let place = (ListId::Popup, inside, 44.0);
    let count = DataField::ALL.len();
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        let Some(field) = DataField::ALL.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, sim_glass::ButtonLook::default());
        let shown = fields::value(view.suite, *field);
        let y = cell.centre().y;
        ui.canvas.text(
            pt(cell.x + 10.0, y),
            bold(12.0, Theme::CYAN).left(),
            field.label(),
        );
        ui.canvas.text_within(
            pt(cell.x + 110.0, y),
            plain(12.0, Theme::WHITE).left(),
            cell.w - 240.0,
            field.title(),
        );
        ui.canvas.runs(
            pt(cell.right() - 10.0, y),
            sim_glass::Align::Right,
            &[
                (bold(12.0, Theme::MAGENTA), &shown.text),
                (bold(8.0, Theme::MAGENTA), shown.unit),
            ],
        );
        ui.hit(cell, Act::Field(*field));
    });
}

/// A list of names, each doing something.
pub(crate) fn chooser(title: &str, options: Vec<(String, Act)>) -> Act {
    Act::Open(Popup::Choices(Box::new(Choices {
        title: title.to_owned(),
        options,
        chosen: None,
    })))
}
