//! Flight plans and waypoints on the memory card.

use alloc::string::String;
use alloc::vec::Vec;

use crate::command::Command;
use crate::demo::{Flier, point};
use crate::navdata::PointKind;
use crate::refusal::{PlanRefusal, Refusal};
use crate::suite::fms::{
    CardCommand, CardJob, CardOutcome, FileFault, PlanCommand, StoredCommand, UserCommand,
};

fn card(flier: &mut Flier, command: CardCommand) -> Result<(), Refusal> {
    let command = Command::Plan(PlanCommand::Card(command));
    flier.suite.command(command, &flier.world)
}

fn plan(flier: &mut Flier, command: PlanCommand) {
    let command = Command::Plan(command);
    flier.suite.command(command, &flier.world).unwrap();
}

/// What the avionics want written: the name and the text.
fn wanted(flier: &Flier) -> (String, String) {
    let fms = &flier.suite.fms;
    match (fms.card.job.clone(), fms.card_text()) {
        (Some(CardJob::Write { name, .. }), Some(text)) => (name, text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stored_plan_goes_to_a_card_and_comes_back_from_it() {
    let mut flier = Flier::touring();
    plan(&mut flier, PlanCommand::Stored(StoredCommand::Save(None)));
    assert_eq!(
        card(&mut flier, CardCommand::ExportPlan(0)),
        Err(PlanRefusal::NoCard.into())
    );
    card(&mut flier, CardCommand::Inserted(Vec::new())).unwrap();
    card(&mut flier, CardCommand::ExportPlan(0)).unwrap();
    let (name, text) = wanted(&flier);
    assert_eq!(
        card(&mut flier, CardCommand::ExportPoints),
        Err(PlanRefusal::CardBusy.into())
    );
    card(&mut flier, CardCommand::Written).unwrap();
    let outcome = flier.suite.fms.card.outcome.clone();
    assert_eq!(outcome, Some(CardOutcome::Exported(name.clone())));
    assert!(flier.suite.fms.card.plans().any(|known| *known == name));

    plan(&mut flier, PlanCommand::Stored(StoredCommand::DeleteAll));
    card(&mut flier, CardCommand::Import(name.clone())).unwrap();
    assert_eq!(flier.suite.fms.card.job, Some(CardJob::Read(name)));
    card(&mut flier, CardCommand::Text(text)).unwrap();
    let fms = &flier.suite.fms;
    assert_eq!(fms.stored.len(), 1);
    assert_eq!(fms.stored[0].title(), fms.plan.title());
    let flown: Vec<_> = fms.plan.points.iter().map(|p| &p.point).collect();
    let read: Vec<_> = fms.stored[0].points.iter().map(|p| &p.point).collect();
    assert_eq!(read, flown);
}

#[test]
fn a_second_export_does_not_write_over_the_first() {
    let mut flier = Flier::touring();
    plan(&mut flier, PlanCommand::Stored(StoredCommand::Save(None)));
    card(&mut flier, CardCommand::Inserted(Vec::new())).unwrap();
    card(&mut flier, CardCommand::ExportPlan(0)).unwrap();
    let (first, _) = wanted(&flier);
    card(&mut flier, CardCommand::Written).unwrap();
    card(&mut flier, CardCommand::ExportPlan(0)).unwrap();
    assert_ne!(wanted(&flier).0, first);
}

#[test]
fn waypoints_are_added_and_none_in_memory_is_changed() {
    let mut flier = Flier::touring();
    let store = |ident: &str, course| {
        let point = point(ident, PointKind::User, course, 9.0);
        PlanCommand::User(UserCommand::Store(alloc::boxed::Box::new(point)))
    };
    flier.suite.fms.user_points.clear();
    plan(&mut flier, store("DOCK", 10.0));
    plan(&mut flier, store("RIDGE", 20.0));
    card(&mut flier, CardCommand::Inserted(Vec::new())).unwrap();
    card(&mut flier, CardCommand::ExportPoints).unwrap();
    let (name, text) = wanted(&flier);
    card(&mut flier, CardCommand::Written).unwrap();

    // Meanwhile one is gone and the other is somewhere else.
    flier.suite.fms.user_points.clear();
    plan(&mut flier, store("RIDGE", 90.0));
    let moved = flier.suite.fms.user_points[0].clone();
    card(&mut flier, CardCommand::Import(name)).unwrap();
    card(&mut flier, CardCommand::Text(text)).unwrap();
    let fms = &flier.suite.fms;
    assert_eq!(
        fms.card.outcome,
        Some(CardOutcome::Imported {
            plan: None,
            stored: 1,
            kept: 1
        })
    );
    assert_eq!(fms.user_points[0], moved);
    assert_eq!(fms.user_points[1].ident, "DOCK");
}

#[test]
fn a_bad_file_or_a_card_pulled_out_changes_nothing_and_is_told() {
    let mut flier = Flier::touring();
    let files = ["A.FPL", "B.gpx"].map(String::from).to_vec();
    card(&mut flier, CardCommand::Inserted(files)).unwrap();
    let before = flier.suite.fms.user_points.clone();
    card(&mut flier, CardCommand::Import(String::from("A.FPL"))).unwrap();
    card(&mut flier, CardCommand::Text(String::from("<flight-plan>"))).unwrap();
    let card_now = &flier.suite.fms.card;
    let bad = CardOutcome::BadFile(FileFault::Unreadable);
    assert_eq!(card_now.outcome, Some(bad));
    assert!(flier.suite.fms.stored.is_empty());

    card(&mut flier, CardCommand::Import(String::from("B.gpx"))).unwrap();
    card(&mut flier, CardCommand::Removed).unwrap();
    let card_now = &flier.suite.fms.card;
    assert_eq!(card_now.outcome, Some(CardOutcome::CardFault));
    assert_eq!(
        (card_now.job.as_ref(), card_now.files.as_ref()),
        (None, None)
    );
    assert_eq!(flier.suite.fms.user_points, before);
    // The text of a file nobody waits for any more is not looked at.
    card(&mut flier, CardCommand::Text(String::from("<gpx/>"))).unwrap();
    assert_eq!(flier.suite.fms.user_points, before);
}
