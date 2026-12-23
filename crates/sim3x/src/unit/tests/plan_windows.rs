//! Working on the active plan and on the plans in memory.

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, Entry, NumberFor, Page, PlanWindow, PointFor, Popup, Tabs, TextFor, Tool,
};
use sim3x_avionics::command::Command;
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanEdit, StoredCommand};

fn plan(command: PlanCommand) -> Act {
    Act::Send(Command::Plan(command))
}

fn stored(command: StoredCommand) -> Act {
    plan(PlanCommand::Stored(command))
}

/// Presses the button that asks before it does `wanted`, and answers yes.
fn sure(crew: &mut Crew, wanted: impl Fn(&Act) -> bool) {
    let asks = |act: &Act| matches!(act, Act::Instead(Popup::Confirm { act, .. }) if wanted(act));
    crew.tap_on(asks);
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts.last().is_some_and(&wanted)));
}

fn idents(plan: &FlightPlan) -> String {
    let idents: Vec<_> = plan.points.iter().map(|p| p.point.ident.as_str()).collect();
    idents.join(" ")
}

/// Enters a waypoint at the end of the list on top.
fn add(crew: &mut Crew, ident: &str) {
    crew.tap_on(|act| matches!(act, Act::Enter(Entry::Point(PointFor::Insert(_)))));
    crew.enter(ident);
}

/// Opens the list of plans as the guide says: MENU twice, then its button.
fn list(crew: &mut Crew) {
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Tool(Tool::StoredPlans)));
}

#[test]
fn a_new_plan_is_written_named_and_flown() {
    let mut crew = Crew::aboard();
    list(&mut crew);
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::All(acts) if acts[0] == stored(StoredCommand::New)));
    let editor = Some(&Popup::Plan(PlanWindow::Stored(0)));
    for ident in ["KELM", "KFOR", "KDUN"] {
        add(&mut crew, ident);
        assert_eq!(crew.top(), editor, "back in the plan after {ident}");
    }
    crew.tap(&Act::Enter(Entry::Text(TextFor::PlanName)));
    crew.enter("HOME");
    // What was changed is the plan in memory, not the one that is flown.
    let fms = &crew.flier.suite.fms;
    assert_eq!(idents(&fms.stored[0]), "KELM KFOR KDUN");
    assert_eq!(fms.stored[0].title(), "HOME");
    assert_eq!(idents(&fms.plan), "VPBRG KTST");
    crew.key(Key::Menu);
    sure(
        &mut crew,
        |act| matches!(act, Act::All(acts) if acts[0] == stored(StoredCommand::Activate(0))),
    );
    assert_eq!(idents(&crew.flier.suite.fms.plan), "KELM KFOR KDUN");
    assert_eq!((crew.top(), crew.unit.state.page), (None, Page::Plan));
}

#[test]
fn a_stored_plan_is_copied_turned_round_and_deleted() {
    let mut crew = Crew::aboard();
    crew.flier
        .send(Command::Plan(PlanCommand::Stored(StoredCommand::Save(
            None,
        ))));
    list(&mut crew);
    let options = |index| Act::Open(Popup::Plan(PlanWindow::Options(index)));
    crew.tap(&options(0));
    crew.tap(&Act::All(vec![stored(StoredCommand::Copy(0)), Act::Close]));
    crew.tap(&options(1));
    crew.key(Key::Menu);
    sure(&mut crew, |act| *act == Act::Edit(PlanEdit::Invert));
    let plans =
        |crew: &Crew| -> Vec<String> { crew.flier.suite.fms.stored.iter().map(idents).collect() };
    assert_eq!(plans(&crew), ["VPBRG KTST", "KTST VPBRG"]);
    assert_eq!(idents(&crew.flier.suite.fms.plan), "VPBRG KTST");
    sure(&mut crew, |act| *act == stored(StoredCommand::Delete(1)));
    assert_eq!(plans(&crew), ["VPBRG KTST"]);
    crew.key(Key::Menu);
    sure(&mut crew, |act| *act == stored(StoredCommand::DeleteAll));
    assert!(plans(&crew).is_empty());
}

#[test]
fn an_approach_is_saved_with_a_stored_plan() {
    let mut crew = Crew::aboard();
    crew.flier
        .send(Command::Plan(PlanCommand::Stored(StoredCommand::Save(
            None,
        ))));
    crew.open(Popup::Plan(PlanWindow::Stored(0)));
    crew.key(Key::Menu);
    crew.tap_on(
        |act| matches!(act, Act::Instead(Popup::Procedures { airport, .. }) if airport == "KTST"),
    );
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Procedure { key, .. }) if key == "R09"));
    crew.tap_on(|act| {
        matches!(act, Act::All(acts) if matches!(
            &acts[0],
            Act::Send(Command::Plan(PlanCommand::Stored(StoredCommand::Load { index: 0, .. })))
        ))
    });
    let fms = &crew.flier.suite.fms;
    assert!(fms.stored[0].approach().is_some() && fms.approach().is_none());
    assert_eq!(crew.top(), Some(&Popup::Plan(PlanWindow::Stored(0))));
}

#[test]
fn the_plan_is_worked_out_with_the_pilots_figures_until_it_is_flown() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Plan);
    let fuel = Act::Enter(Entry::Number(NumberFor::PlanFuel));
    let speed = Act::Enter(Entry::Number(NumberFor::PlanSpeed));
    crew.look();
    assert!(!crew.offers(|act| *act == fuel || *act == speed));
    crew.flier.fault = |sensed| {
        sensed.on_ground = true;
        sensed.engine.fuel_flow_gph = Some(1.0);
        if let Some(fix) = &mut sensed.gps {
            fix.ground_speed_kt = 0.0;
        }
    };
    crew.pass(1.0);
    // The leg's time and the fuel for it.
    crew.unit.state.tabs.insert(Tabs::Plan, 3 + 8 * 4);
    crew.look();
    assert!(crew.lettered("__._") > 0);
    crew.tap(&fuel);
    crew.enter("10");
    crew.tap(&speed);
    crew.enter("120");
    let suite = &crew.flier.suite;
    let plan = &suite.fms.plan;
    assert_eq!((plan.fuel_gph, plan.speed_kt), (Some(10.0), Some(120.0)));
    let gallons = suite.fms.guidance.unwrap().distance_nm / 120.0 * 10.0;
    assert!(crew.lettered(&format!("{gallons:.1}")) > 0);
    assert_eq!(crew.lettered("__._"), 0);
}

#[test]
fn vectors_to_final_are_shown_and_cancelled() {
    let mut crew = Crew::aboard();
    let load = PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: "R09".to_owned(),
        transition: Some("ALPHA".to_owned()),
        activate: false,
    };
    crew.flier.send(Command::Plan(load));
    crew.unit.state.show(Page::Plan);
    crew.key(Key::Menu);
    // An approach that is only loaded has a button of its own name.
    crew.tap(&Act::Instead(Popup::Plan(PlanWindow::Approach)));
    crew.tap_on(
        |act| matches!(act, Act::All(acts) if acts[0] == plan(PlanCommand::VectorsToFinal)),
    );
    assert!(crew.flier.suite.fms.on_vectors());
    assert_eq!(crew.top(), None);
    crew.key(Key::Menu);
    assert_eq!(crew.lettered("Cancel Vectors-to-Final"), 1);
    crew.tap(&plan(PlanCommand::ActivateApproach));
    assert_eq!(crew.lettered("Cancel Vectors-to-Final"), 0);
    let fms = &crew.flier.suite.fms;
    assert!(fms.approach_active() && !fms.on_vectors());
    // The menu stays, and vectors are offered again.
    crew.tap(&plan(PlanCommand::VectorsToFinal));
    assert!(crew.flier.suite.fms.on_vectors());
}

#[test]
fn a_leg_of_the_approach_offers_to_activate_it() {
    let mut crew = Crew::aboard();
    let load = PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: "R09".to_owned(),
        transition: Some("ALPHA".to_owned()),
        activate: false,
    };
    crew.flier.send(Command::Plan(load));
    crew.unit.state.show(Page::Plan);
    crew.look();
    crew.tap(&Act::Open(Popup::Plan(PlanWindow::Point(1))));
    crew.tap_on(
        |act| matches!(act, Act::All(acts) if acts[0] == plan(PlanCommand::ActivateApproach)),
    );
    let fms = &crew.flier.suite.fms;
    assert!(fms.approach_active());
    let last = fms.plan.points.len() - 1;
    let fixed = (0..=last).filter(|index| fms.plan.is_fixed(*index)).count();
    // From the final approach fix to the runway nothing can be taken out by itself.
    assert_eq!(fixed, 2);
}
