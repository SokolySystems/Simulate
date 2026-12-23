//! Flight plans and user waypoints on the memory card.

use super::crew::Crew;
use super::direct::marked;
use crate::unit::Key;
use crate::unit::act::{Act, CardWindow, PlanWindow, Popup, Tool};
use sim3x_avionics::Command;
use sim3x_avionics::suite::fms::{CardCommand, CardJob, PlanCommand, StoredCommand};

/// The host tells of the card.
fn host(crew: &mut Crew, command: CardCommand) {
    crew.flier.send(Command::Plan(PlanCommand::Card(command)));
    crew.look();
}

/// The host does the job that is waiting, and keeps what it writes in `files`.
fn serve(crew: &mut Crew, files: &mut Vec<(String, String)>) {
    let fms = &crew.flier.suite.fms;
    let done = match fms.card.job.clone().unwrap() {
        CardJob::Read(name) => {
            let file = files.iter().find(|(known, _)| *known == name);
            CardCommand::Text(file.unwrap().1.clone())
        }
        CardJob::Write { name, .. } => {
            files.push((name, fms.card_text().unwrap()));
            CardCommand::Written
        }
    };
    host(crew, done);
}

fn card(command: CardCommand) -> Act {
    Act::Send(Command::Plan(PlanCommand::Card(command)))
}

/// Touches the menu's row that leads to `part`.
fn choose(crew: &mut Crew, part: &str) {
    crew.key(Key::Menu);
    crew.tap_on(|act| {
        matches!(act, Act::Instead(_) | Act::All(_)) && format!("{act:?}").contains(part)
    });
}

/// Says yes to the question on top.
fn yes(crew: &mut Crew) {
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.first() == Some(&Act::Close)));
}

#[test]
fn a_flight_plan_is_exported_deleted_and_imported_again() {
    let mut crew = Crew::aboard();
    let mut files = Vec::new();
    let save = PlanCommand::Stored(StoredCommand::Save(None));
    crew.flier.send(Command::Plan(save));
    crew.open(Popup::Tool(Tool::StoredPlans));
    crew.tap(&Act::Open(Popup::Plan(PlanWindow::Options(0))));
    let export = |act: &Act| matches!(act, Act::All(acts) if acts.contains(&card(CardCommand::ExportPlan(0))));
    crew.tap_on(export);
    assert_eq!(crew.lettered("No Memory Card"), 1);
    crew.key(Key::Back);

    host(&mut crew, CardCommand::Inserted(Vec::new()));
    crew.tap(&Act::Open(Popup::Plan(PlanWindow::Options(0))));
    crew.tap_on(export);
    assert_eq!(crew.lettered("Please Wait"), 1);
    serve(&mut crew, &mut files);
    assert_eq!(crew.lettered(&format!("Exported to {}", files[0].0)), 1);
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.contains(&card(CardCommand::Seen))));
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::StoredPlans)));

    let before = crew.flier.suite.fms.stored.clone();
    let delete = StoredCommand::DeleteAll;
    crew.flier.send(Command::Plan(PlanCommand::Stored(delete)));
    choose(&mut crew, "Card(Plans)");
    let name = files[0].0.clone();
    crew.tap(&card(CardCommand::Import(name)));
    serve(&mut crew, &mut files);
    assert_eq!(crew.lettered("imported"), 1);
    let after = &crew.flier.suite.fms.stored;
    assert_eq!(after.len(), 1);
    let points = |plan: &sim3x_avionics::suite::fms::FlightPlan| {
        let points = plan.points.iter().map(|p| p.point.clone());
        points.collect::<Vec<_>>()
    };
    assert_eq!(points(&after[0]), points(&before[0]));
}

#[test]
fn user_waypoints_are_written_and_read_once_the_pilot_says_yes() {
    let mut crew = Crew::aboard();
    let mut files = Vec::new();
    marked(&mut crew);
    crew.key(Key::Back);
    let before = crew.flier.suite.fms.user_points.clone();
    assert!(!before.is_empty());
    host(&mut crew, CardCommand::Inserted(Vec::new()));
    crew.open(Popup::Tool(Tool::UserPoints));
    choose(&mut crew, "ExportPoints");
    assert_eq!(crew.flier.suite.fms.card.job, None);
    yes(&mut crew);
    serve(&mut crew, &mut files);
    crew.key(Key::Back);

    crew.flier.suite.fms.user_points.clear();
    choose(&mut crew, "Import(");
    assert_eq!(crew.flier.suite.fms.card.job, None);
    yes(&mut crew);
    serve(&mut crew, &mut files);
    assert_eq!(crew.top(), Some(&Popup::Card(CardWindow::Points)));
    let names = |points: &[sim3x_avionics::navdata::NavPoint]| {
        let names = points.iter().map(|p| p.ident.clone());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names(&crew.flier.suite.fms.user_points), names(&before));
}

#[test]
fn a_file_that_cannot_be_read_is_told_and_nothing_is_stored() {
    let mut crew = Crew::aboard();
    let mut files = vec![("BAD.FPL".to_owned(), "<flight-plan>".to_owned())];
    host(&mut crew, CardCommand::Inserted(vec!["BAD.FPL".to_owned()]));
    crew.open(Popup::Tool(Tool::StoredPlans));
    choose(&mut crew, "Card(Plans)");
    crew.tap(&card(CardCommand::Import("BAD.FPL".to_owned())));
    serve(&mut crew, &mut files);
    assert_eq!(crew.lettered("Import failed"), 1);
    assert!(crew.flier.suite.fms.stored.is_empty());
}
