//! What can be done with a point of a flight plan and with the approach in it.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::{AltitudeLimit, PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::{FlightPlan, PlanCommand, PlanEdit, PlanPoint, PointOrigin};

use super::super::View;
use super::super::act::{Act, Entry, ListId, NumberFor, PlanWindow, PointFor, Popup, TextFor};
use super::super::forms::{self, Row, Tile};
use super::super::page::of_approach;
use super::super::planning::Worked;
use super::super::style::{bold, plain};

/// An altitude limit as it is written in the plan.
pub(crate) fn limit(limit: AltitudeLimit) -> String {
    match limit {
        AltitudeLimit::At(ft) => format!("{ft:.0}FT"),
        AltitudeLimit::AtOrAbove(ft) => format!("+{ft:.0}FT"),
        AltitudeLimit::AtOrBelow(ft) => format!("-{ft:.0}FT"),
        AltitudeLimit::Between(low, high) => format!("{low:.0}-{high:.0}FT"),
    }
}

/// Draws a window about a flight plan.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, what: PlanWindow) {
    match what {
        PlanWindow::Point(index) => point(ui, view, window, index),
        PlanWindow::Options(index) => super::stored::options(ui, view, window, index),
        PlanWindow::Stored(index) => super::stored::editor(ui, view, window, index),
        PlanWindow::Approach => approach(ui, view, window),
    }
}

fn point(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let worked = view.state.worked_on();
    let plan = worked.plan(view.suite);
    let Some((plan, planned)) = plan.and_then(|plan| Some((plan, plan.points.get(index)?))) else {
        let inside = ui.window(window, "Waypoint", Some(Act::Nothing));
        forms::nothing(ui, inside, "Not in the flight plan");
        return;
    };
    let inside = ui.window(window, &planned.point.ident, Some(Act::Nothing));
    let (head, body) = inside.split_top(30.0);
    let name = pt(head.centre().x, head.y + 12.0);
    ui.canvas
        .text_within(name, plain(12.0, Theme::WHITE), head.w, &planned.point.name);
    let mut tiles = Vec::new();
    if worked == Worked::Active {
        tiles.extend(flown(planned, index));
    }
    tiles.extend(edited(plan, planned, index));
    forms::grid(ui, body, 2, 66.0, tiles);
    let words = match &planned.origin {
        PointOrigin::Pilot => return,
        PointOrigin::Airway(route) => format!("Part of {route}"),
        PointOrigin::Procedure(kind) => {
            let title = plan.procedure(*kind).map(|loaded| loaded.title.as_str());
            format!("Part of {}", title.unwrap_or("a procedure"))
        }
    };
    let foot = pt(inside.centre().x, inside.bottom() - 8.0);
    ui.canvas.text(foot, bold(10.0, Theme::LABEL), &words);
}

/// Flying to a point of the active plan.
fn flown(planned: &PlanPoint, index: usize) -> Vec<Tile> {
    let ident = &planned.point.ident;
    let leg = Popup::asking(
        format!("Activate the leg to {ident}?"),
        Act::Send(Command::Plan(PlanCommand::ActivateLeg(index))),
    );
    let mut tiles = vec![
        Tile::new("Activate\nLeg", Act::Instead(leg)).enabled(index > 0),
        Tile::new(
            "Direct-To",
            Act::Take(PointFor::Direct, Box::new(planned.point.clone())),
        ),
    ];
    if of_approach(planned) {
        let act = Act::Send(Command::Plan(PlanCommand::ActivateApproach));
        let act = Act::All(vec![act, Act::CloseAll]);
        tiles.push(Tile::new("Activate\nApproach", act));
    }
    tiles
}

/// Changing the plan at one of its points.
fn edited(plan: &FlightPlan, planned: &PlanPoint, index: usize) -> Vec<Tile> {
    let ident = &planned.point.ident;
    let insert = |place| Act::Enter(Entry::Point(PointFor::Insert(place)));
    let own = planned.origin == PointOrigin::Pilot;
    let altitude = planned.limit.map_or_else(|| "____".to_owned(), limit);
    let airport = planned.point.kind == PointKind::Airport;
    let approaches = Popup::Procedures {
        airport: ident.clone(),
        kind: ProcedureKind::Approach,
    };
    let up = PlanEdit::Move(index, index.saturating_sub(1));
    let remove = Popup::asking(
        format!("Remove {ident} from the flight plan?"),
        Act::Edit(PlanEdit::Remove(index)),
    );
    vec![
        Tile::new("Insert\nBefore", insert(index)),
        Tile::new("Insert\nAfter", insert(index.wrapping_add(1))),
        Tile::new(
            "Load\nAirway",
            Act::Enter(Entry::Text(TextFor::Airway(index))),
        )
        .enabled(!of_approach(planned)),
        Tile::new(
            "Altitude",
            Act::Enter(Entry::Number(NumberFor::LimitAt(index))),
        )
        .value(altitude),
        Tile::new(
            "Waypoint\nInfo",
            Act::Take(PointFor::Look, Box::new(planned.point.clone())),
        ),
        Tile::new("Select\nApproach", Act::Instead(approaches)).enabled(airport),
        Tile::new("Move\nUp", Act::All(vec![Act::Edit(up), Act::CloseAll]))
            .enabled(own && index > 0),
        Tile::new("Remove", Act::Instead(remove)).enabled(!plan.is_fixed(index)),
    ]
}

/// The approach that is loaded and not yet flown.
fn approach(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let Some(loaded) = view.suite.fms.approach() else {
        let inside = ui.window(window, "Approach", Some(Act::Nothing));
        forms::nothing(ui, inside, "No Approach");
        return;
    };
    let title = format!("{} {}", loaded.airport, loaded.title);
    let inside = ui.window(window, &title, Some(Act::Nothing));
    let plan = |name: &str, command| {
        let act = Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll]);
        Row::Button(name.to_owned(), act)
    };
    let remove = PlanEdit::RemoveProcedure(ProcedureKind::Approach);
    let rows = [
        plan("Activate Approach", PlanCommand::ActivateApproach),
        plan("Activate Vectors-to-Final", PlanCommand::VectorsToFinal),
        plan("Remove Approach", PlanCommand::Edit(remove)),
    ];
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}
