//! The flight plans in memory: their list, what can be done with one, and changing it.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::fms::{FlightPlan, MAX_STORED, PlanCommand, PlanEdit, StoredCommand};

use super::super::View;
use super::super::act::{Act, DraftAct, Entry, ListId, Page, PlanWindow, Popup, TextFor};
use super::super::forms::{self, Row};
use super::super::page::{Listed, plan_list};
use super::super::style::{bold, distance, plain};

fn send(command: StoredCommand) -> Act {
    Act::Send(Command::Plan(PlanCommand::Stored(command)))
}

/// The list.
pub(super) fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let plans = &view.suite.fms.stored;
    if plans.is_empty() {
        forms::nothing(ui, area, "No Flight Plans");
        return;
    }
    let place = (ListId::Popup, area, 56.0);
    forms::list(ui, view.state, place, plans.len(), |ui, index, cell| {
        let Some(plan) = plans.get(index) else { return };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let (left, wide) = (cell.x + 12.0, cell.w - 24.0);
        let title = bold(13.5, Theme::CYAN).left();
        ui.canvas
            .text_within(pt(left, cell.y + 17.0), title, wide, &plan.title());
        let line = plain(11.0, Theme::WHITE).left();
        ui.canvas
            .text_within(pt(left, cell.y + 38.0), line, wide, &summary(plan));
        ui.hit(cell, Act::Open(Popup::Plan(PlanWindow::Options(index))));
    });
}

/// How long a plan is, and the approach saved with it.
fn summary(plan: &FlightPlan) -> String {
    let count = plan.points.len();
    let length = distance(plan.length_nm());
    let approach = plan
        .approach()
        .map(|loaded| format!("   {} {}", loaded.airport, loaded.title));
    format!(
        "{count} waypoints   {length} NM{}",
        approach.unwrap_or_default()
    )
}

/// The menu of the list.
pub(super) fn list_menu(view: &View<'_>) -> Vec<Row> {
    let plans = &view.suite.fms.stored;
    let mut rows = Vec::new();
    if plans.len() < MAX_STORED {
        let fresh = Popup::Plan(PlanWindow::Stored(plans.len()));
        rows.push(Row::Button(
            "New Flight Plan".to_owned(),
            Act::All(vec![send(StoredCommand::New), Act::Instead(fresh)]),
        ));
    }
    if !plans.is_empty() {
        let question = "Delete all flight plans?";
        let all = send(StoredCommand::DeleteAll);
        rows.push(Row::sure("Delete All", question, all));
    }
    if plans.len() < MAX_STORED {
        rows.push(super::card::import_plan());
    }
    rows
}

/// What can be done with the plan touched in the list.
pub(super) fn options(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let Some(plan) = view.suite.fms.stored.get(index) else {
        missing(ui, window);
        return;
    };
    let inside = ui.window(window, &plan.title(), Some(Act::Nothing));
    let rows = [
        activate(index),
        Row::Button(
            "Edit".to_owned(),
            Act::Instead(Popup::Plan(PlanWindow::Stored(index))),
        ),
        Row::Button(
            "Copy".to_owned(),
            Act::All(vec![send(StoredCommand::Copy(index)), Act::Close]),
        ),
        Row::sure(
            "Delete",
            &format!("Delete {}?", plan.title()),
            send(StoredCommand::Delete(index)),
        ),
        super::card::export_plan(index),
    ];
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

fn activate(index: usize) -> Row {
    let act = send(StoredCommand::Activate(index));
    let act = Act::All(vec![act, Act::Show(Page::Plan)]);
    Row::sure("Activate", "Activate this flight plan?", act)
}

/// The menu of one plan.
pub(super) fn plan_menu(view: &View<'_>, index: usize) -> Vec<Row> {
    let Some(plan) = view.suite.fms.stored.get(index) else {
        return Vec::new();
    };
    let mut rows = vec![
        activate(index),
        Row::Value(
            "Name".to_owned(),
            plan.title(),
            Act::Enter(Entry::Text(TextFor::PlanName)),
        ),
        Row::Button("Edit on Map".to_owned(), Act::Draft(DraftAct::Begin)),
    ];
    if plan.approach().is_some() {
        let remove = PlanEdit::RemoveProcedure(ProcedureKind::Approach);
        rows.push(Row::Button(
            "Remove Approach".to_owned(),
            Act::All(vec![Act::Edit(remove), Act::Close]),
        ));
    } else {
        let act = Act::Edit(PlanEdit::Invert);
        rows.push(Row::sure("Invert", "Invert this flight plan?", act));
    }
    let airport = plan.destination().or(view.suite.nearest_airport.as_ref());
    if let Some(airport) = airport {
        let approaches = Popup::Procedures {
            airport: airport.ident.clone(),
            kind: ProcedureKind::Approach,
        };
        rows.push(Row::Button(
            "Select Approach".to_owned(),
            Act::Instead(approaches),
        ));
    }
    rows
}

/// One plan, to be changed: its name, what it is worked out with and its points.
pub(super) fn editor(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let Some(plan) = view.suite.fms.stored.get(index) else {
        missing(ui, window);
        return;
    };
    let inside = ui.window(window, "", Some(Act::Nothing));
    let (top, body) = inside.split_top(46.0);
    let name = Rect::centred(top.centre(), top.w * 0.6, 40.0);
    let look = ButtonLook::default().sized(13.5).coloured(Theme::CYAN);
    let enter = Act::Enter(Entry::Text(TextFor::PlanName));
    ui.button(name, &plan.title(), look, enter);
    let listed = Listed::stored(plan);
    plan_list(ui, view, (ListId::Popup, body), &listed, Vec::new());
}

fn missing(ui: &mut Ui<'_, '_, Act>, window: Rect) {
    let inside = ui.window(window, "Flight Plan", Some(Act::Nothing));
    forms::nothing(ui, inside, "No such flight plan");
}
