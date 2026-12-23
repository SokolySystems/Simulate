//! What can be done with a point of the flight plan.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::{AltitudeLimit, PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::{PlanCommand, PlanPoint, PointOrigin};

use super::super::View;
use super::super::act::{Act, Entry, NumberFor, PointFor, Popup, TextFor};
use super::super::forms::{self, Tile};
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

/// Draws the window.
pub(super) fn point(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let fms = &view.suite.fms;
    let Some(planned) = fms.plan.points.get(index) else {
        let inside = ui.window(window, "Waypoint", Some(Act::Nothing));
        forms::nothing(ui, inside, "Not in the flight plan");
        return;
    };
    let ident = &planned.point.ident;
    let inside = ui.window(window, ident, Some(Act::Nothing));
    let (head, body) = inside.split_top(30.0);
    let name = pt(head.centre().x, head.y + 12.0);
    ui.canvas
        .text_within(name, plain(12.0, Theme::WHITE), head.w, &planned.point.name);
    forms::grid(ui, body, 2, 74.0, choices(planned, index));
    if planned.origin != PointOrigin::Pilot {
        let foot = pt(inside.centre().x, inside.bottom() - 8.0);
        ui.canvas.text(
            foot,
            bold(10.0, Theme::LABEL),
            "Part of a procedure or airway",
        );
    }
}

/// What can be done with a point of the plan.
fn choices(planned: &PlanPoint, index: usize) -> Vec<Tile> {
    let ident = &planned.point.ident;
    let plan = |command| Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll]);
    let sure = |question: String, command| {
        Act::Instead(Popup::Confirm {
            question,
            act: Box::new(Act::Send(Command::Plan(command))),
        })
    };
    let own = planned.origin == PointOrigin::Pilot;
    let missed = PlanCommand::ActivateLeg(index);
    let altitude = planned.limit.map_or_else(|| "---".to_owned(), limit);
    let airport = planned.point.kind == PointKind::Airport;
    let approaches = Popup::Procedures {
        airport: ident.clone(),
        kind: ProcedureKind::Approach,
    };
    vec![
        Tile::new(
            "Activate\nLeg",
            sure(format!("Activate the leg to {ident}?"), missed),
        )
        .enabled(index > 0),
        Tile::new(
            "Direct-To",
            Act::Take(PointFor::Direct, Box::new(planned.point.clone())),
        ),
        Tile::new(
            "Insert\nBefore",
            Act::Enter(Entry::Point(PointFor::Insert(index))),
        ),
        Tile::new(
            "Insert\nAfter",
            Act::Enter(Entry::Point(PointFor::Insert(index.wrapping_add(1)))),
        ),
        Tile::new(
            "Load\nAirway",
            Act::Enter(Entry::Text(TextFor::Airway(index))),
        )
        .enabled(own),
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
        Tile::new(
            "Move\nUp",
            plan(PlanCommand::Move(index, index.saturating_sub(1))),
        )
        .enabled(own && index > 0),
        Tile::new(
            "Remove",
            sure(
                format!("Remove {ident} from the flight plan?"),
                PlanCommand::Remove(index),
            ),
        )
        .enabled(own),
    ]
}
