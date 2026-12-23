//! Direct to a waypoint.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::{NavPoint, PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::{LegKind, PlanCommand};

use super::super::View;
use super::super::act::{Act, Entry, NumberFor, PlaceFor, PointFor, Popup};
use super::super::fields::{self, magnetic};
use super::super::forms::{self, Row, Tile};
use super::super::page;
use super::super::style::{bold, distance, plain};
use super::super::symbols::{self, Ground};
use super::menus::procedures_airport;

/// The waypoint offered: the one chosen, else the one being flown to.
fn offered<'a>(view: &View<'a>) -> Option<&'a NavPoint> {
    let flown = view.suite.fms.leg.as_ref().map(|leg| &leg.to.point);
    view.state.direct.as_ref().or(flown)
}

/// Draws the window.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Direct-To", Some(Act::Nothing));
    let point = offered(view);
    let (head, rest) = inside.split_top(76.0);
    ui.button_body(head, ButtonLook::default());
    ui.hit(head, Act::Enter(Entry::Point(PointFor::Direct)));
    let left = head.x + 56.0;
    let ident = bold(20.0, Theme::CYAN).left();
    if let Some(point) = point {
        let place = (pt(head.x + 28.0, head.centre().y), 13.0);
        symbols::known(ui.canvas, view.db, place, point, Ground::Coloured);
        ui.canvas.text(pt(left, head.y + 26.0), ident, &point.ident);
        let name = format!("{}  {}", point.name, point.region);
        ui.canvas.text_within(
            pt(left, head.y + 54.0),
            plain(12.5, Theme::WHITE).left(),
            head.w - 70.0,
            &name,
        );
    } else {
        ui.canvas.text(pt(left, head.centre().y), ident, "_____");
    }
    let body = facts(ui, view, rest, point);
    buttons(ui, view, body, point);
}

fn facts(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: Option<&NavPoint>) -> Rect {
    let (facts, rest) = area.split_top(150.0);
    let suite = view.suite;
    let here = suite.sensed.gps.map(|fix| fix.at);
    let nothing = || "___".to_owned();
    let to = here.zip(point);
    let bearing = to.map_or_else(nothing, |(at, p)| magnetic(suite, at.course_deg(p.at)));
    let reach = to.map_or_else(nothing, |(at, p)| distance(at.distance_nm(p.at)));
    let height = point.and_then(|p| p.elevation_ft);
    let elevation = height.map_or_else(nothing, |ft| format!("{ft:.0}"));
    let tuned = point.and_then(|p| p.khz);
    let (frequency, unit) = tuned.map_or_else(Default::default, fields::frequency);
    let cells = [
        ("Bearing", bearing, ""),
        ("Distance", reach, "NM"),
        ("Elevation", elevation, "FT"),
        ("Frequency", frequency, unit),
    ];
    let grid = Rect::new(facts.x, facts.y + 10.0, facts.w, 130.0);
    for (index, (name, value, unit)) in cells.into_iter().enumerate() {
        let cell = grid.cell([2, 2], [index % 2, index / 2], 6.0);
        ui.canvas.frame(cell, 1.0, Theme::RULE);
        let top = pt(cell.centre().x, cell.y + 17.0);
        ui.canvas.text(top, plain(11.0, Theme::LABEL), name);
        ui.canvas.runs(
            pt(cell.centre().x, cell.y + 41.0),
            Align::Centre,
            &[
                (bold(17.0, Theme::WHITE), &value),
                (bold(9.0, Theme::WHITE), unit),
            ],
        );
    }
    rest
}

fn buttons(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: Option<&NavPoint>) {
    let plan = |command| Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll]);
    let fms = &view.suite.fms;
    let leg = fms.leg.as_ref();
    let direct =
        leg.is_some_and(|leg| matches!(leg.kind, LegKind::DirectTo | LegKind::DirectToPlan(_)));
    let there = leg
        .zip(point)
        .is_some_and(|(leg, point)| leg.to.point.ident == point.ident);
    let with = |act: fn(Box<NavPoint>) -> Act| {
        point.map_or(Act::Nothing, |point| act(Box::new(point.clone())))
    };
    let go = with(|point| {
        let command = Command::Plan(PlanCommand::DirectTo(point, None));
        Act::All(vec![Act::Send(command), Act::CloseAll])
    });
    let tiles = vec![
        Tile::new("Activate", go)
            .selected(point.is_some())
            .enabled(point.is_some()),
        Tile::new("Resume\nFlight Plan", plan(PlanCommand::CancelDirect))
            .enabled(direct && !fms.plan.points.is_empty()),
        Tile::new("Stop\nNavigation", plan(PlanCommand::Clear)).enabled(leg.is_some()),
        page::plan_source(view),
        Tile::new(
            "Set Course",
            Act::Enter(Entry::Number(NumberFor::DirectCourse)),
        )
        .enabled(direct && there),
        Tile::new(
            "Waypoint\nInfo",
            with(|point| Act::Take(PointFor::Look, point)),
        )
        .enabled(point.is_some()),
    ];
    let place = Rect::new(area.x, area.y + 12.0, area.w, area.h);
    forms::grid(ui, place, 3, 76.0, tiles);
}

/// The window's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let place = Act::Enter(Entry::Place(PlaceFor::Direct));
    let mut rows = vec![Row::Button(
        "Enter Coordinates".to_owned(),
        Act::All(vec![Act::Close, place]),
    )];
    let airport = offered(view)
        .filter(|point| point.kind == PointKind::Airport)
        .map(|point| point.ident.clone())
        .or_else(|| procedures_airport(view));
    if let Some(airport) = airport {
        let approaches = Popup::Procedures {
            airport,
            kind: ProcedureKind::Approach,
        };
        rows.push(Row::Button(
            "Select Approach".to_owned(),
            Act::Instead(approaches),
        ));
    }
    rows
}
