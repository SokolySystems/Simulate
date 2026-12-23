//! The memory card: choosing a file to import, and how reading or writing one went.

use sim_glass::{ButtonLook, Rect, Theme, Ui};

use sim3x_avionics::command::Command;
use sim3x_avionics::suite::fms::{Card, CardCommand, PlanCommand};

use super::super::View;
use super::super::act::{Act, CardWindow, ListId, Popup};
use super::super::forms::{self, Row, Tile};
use super::super::style::plain;

fn send(command: CardCommand) -> Act {
    Act::Send(Command::Plan(PlanCommand::Card(command)))
}

/// Takes the place of the window on top. What was told of an earlier job is over.
fn instead(which: CardWindow) -> Act {
    Act::All(vec![
        send(CardCommand::Seen),
        Act::Instead(Popup::Card(which)),
    ])
}

/// Imports a flight plan.
pub(super) fn import_plan() -> Row {
    Row::Button("Import".to_owned(), instead(CardWindow::Plans))
}

/// Exports the stored flight plan at the index.
pub(super) fn export_plan(index: usize) -> Row {
    let export = send(CardCommand::ExportPlan(index));
    let act = Act::All(vec![export, Act::Instead(Popup::Card(CardWindow::Written))]);
    Row::Button("Export".to_owned(), act)
}

/// Asks, and then does `command` and shows how it goes.
fn asking(question: String, command: CardCommand, which: CardWindow) -> Popup {
    let act = Act::All(vec![send(command), Act::Open(Popup::Card(which))]);
    Popup::asking(question, act)
}

/// The menu of the user waypoints.
pub(super) fn points_menu(view: &View<'_>) -> Vec<Row> {
    let card = &view.suite.fms.card;
    let mut files = card.points();
    let import = match (files.next(), files.next()) {
        (Some(only), None) => Act::Instead(importing(only)),
        _ => instead(CardWindow::Points),
    };
    let export = if card.files.is_some() {
        let question = "Export the user waypoints?".to_owned();
        Act::Instead(asking(
            question,
            CardCommand::ExportPoints,
            CardWindow::Written,
        ))
    } else {
        instead(CardWindow::Written)
    };
    vec![
        Row::Button("Import".to_owned(), import),
        Row::Button("Export".to_owned(), export),
    ]
}

fn importing(name: &str) -> Popup {
    let question = format!("Import the user waypoints of {name}?");
    asking(
        question,
        CardCommand::Import(name.to_owned()),
        CardWindow::Points,
    )
}

/// Draws it.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, which: CardWindow) {
    let card = &view.suite.fms.card;
    let title = match which {
        CardWindow::Plans => "Import Flight Plan",
        CardWindow::Points => "Import User Waypoints",
        CardWindow::Written => "Export",
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    if let Some(told) = told(card, which) {
        let seen = Act::All(vec![send(CardCommand::Seen), Act::Close]);
        let body = super::footer(ui, inside, vec![Tile::new("OK", seen)]);
        let look = plain(14.0, Theme::WHITE);
        let lines: Vec<String> = told
            .lines()
            .flat_map(|line| forms::wrapped(ui, look, body.w - 24.0, line))
            .collect();
        ui.lines(body, &lines.join("\n"), look);
        return;
    }
    let files: Vec<&String> = match which {
        CardWindow::Plans => card.plans().collect(),
        CardWindow::Points | CardWindow::Written => card.points().collect(),
    };
    let place = (ListId::Popup, inside, forms::ROW);
    forms::list(ui, view.state, place, files.len(), |ui, index, cell| {
        let Some(name) = files.get(index) else { return };
        let act = match which {
            CardWindow::Plans => send(CardCommand::Import((*name).clone())),
            _ => Act::Instead(importing(name)),
        };
        let look = ButtonLook::default().sized(13.0).coloured(Theme::CYAN);
        ui.button(cell.inset(2.0), name, look, act);
    });
}

/// What there is to tell instead of files to choose from.
fn told(card: &Card, which: CardWindow) -> Option<String> {
    if let Some(outcome) = &card.outcome {
        return Some(outcome.message());
    }
    let words = match which {
        _ if card.files.is_none() => "No Memory Card",
        _ if card.job.is_some() => "Please Wait",
        CardWindow::Plans if card.plans().next().is_none() => "No Flight Plans",
        CardWindow::Points if card.points().next().is_none() => "No User Waypoints",
        // Nothing is being written: the avionics did not take it on.
        CardWindow::Written => "Nothing exported",
        _ => return None,
    };
    Some(words.to_owned())
}
