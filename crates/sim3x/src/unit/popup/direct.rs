//! Direct to a waypoint.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::navdata::{NavPoint, PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::{LegKind, PlanCommand};

use super::super::View;
use super::super::act::{Act, Entry, NumberFor, PointFor, Popup};
use super::super::forms::{self, Tile};
use super::super::style::{bold, compass, distance, plain};
use super::super::symbols;

/// The waypoint offered: the one entered, else the one being flown to, else the
/// nearest airport.
fn offered<'a>(view: &View<'a>) -> Option<&'a NavPoint> {
    let suite = view.suite;
    let flown = suite.fms.leg.as_ref().map(|leg| &leg.to.point);
    let looked = view.state.map.cursor.and(view.state.looked_up.as_ref());
    view.state
        .direct
        .as_ref()
        .or(looked)
        .or(flown)
        .or(suite.nearest_airport.as_ref())
}

/// Draws the window.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Direct-To", Some(Act::Nothing));
    let point = offered(view);
    let (head, rest) = inside.split_top(76.0);
    ui.button_body(head, ButtonLook::default());
    ui.hit(head, Act::Enter(Entry::Point(PointFor::Direct)));
    let Some(point) = point else {
        ui.lines(head, "Touch to enter a waypoint", bold(14.0, Theme::CYAN));
        return;
    };
    symbols::point(ui.canvas, pt(head.x + 28.0, head.centre().y), 13.0, point);
    let left = head.x + 56.0;
    ui.canvas.text(
        pt(left, head.y + 26.0),
        bold(20.0, Theme::CYAN).left(),
        &point.ident,
    );
    let name = format!("{}  {}", point.name, point.region);
    ui.canvas.text_within(
        pt(left, head.y + 54.0),
        plain(12.5, Theme::WHITE).left(),
        head.w - 70.0,
        &name,
    );
    let body = facts(ui, view, rest, point);
    buttons(ui, view, body, point);
}

fn facts(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: &NavPoint) -> Rect {
    let (facts, rest) = area.split_top(150.0);
    let suite = view.suite;
    let here = suite.sensed.gps.map(|fix| fix.at);
    let bearing = here.map_or_else(
        || "___".to_owned(),
        |at| {
            let bearing = at.course_deg(point.at) - suite.flight.variation_deg;
            format!("{}°", compass(wrap_360(bearing)))
        },
    );
    let reach = here.map_or_else(|| "___".to_owned(), |at| distance(at.distance_nm(point.at)));
    let elevation = point
        .elevation_ft
        .map_or_else(|| "___".to_owned(), |ft| format!("{ft:.0}"));
    let khz = point.khz.map_or_else(String::new, |khz| {
        format!("{:.2}", f64::from(khz) / 1_000.0)
    });
    let cells = [
        ("Bearing", bearing, ""),
        ("Distance", reach, "NM"),
        ("Elevation", elevation, "FT"),
        ("Frequency", khz, ""),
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

fn buttons(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, point: &NavPoint) {
    let plan = |command| Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll]);
    let fms = &view.suite.fms;
    let direct = matches!(
        fms.leg.as_ref().map(|leg| leg.kind),
        Some(LegKind::DirectTo | LegKind::DirectToPlan(_))
    );
    let there = fms
        .leg
        .as_ref()
        .is_some_and(|leg| leg.to.point.ident == point.ident);
    let airport = point.kind == PointKind::Airport;
    let approach = Popup::Procedures {
        airport: point.ident.clone(),
        kind: ProcedureKind::Approach,
    };
    let go = PlanCommand::DirectTo(Box::new(point.clone()), None);
    let tiles = vec![
        Tile::new("Activate\nDirect-To", plan(go)).selected(true),
        Tile::new(
            "Set Course",
            Act::Enter(Entry::Number(NumberFor::DirectCourse)),
        )
        .enabled(direct && there),
        Tile::new("Resume\nFlight Plan", plan(PlanCommand::CancelDirect)).enabled(direct),
        Tile::new("Select\nApproach", Act::Open(approach)).enabled(airport),
        Tile::new(
            "Waypoint\nInfo",
            Act::Take(PointFor::Look, Box::new(point.clone())),
        ),
        Tile::new("VNAV", Act::Open(Popup::Vnav)).enabled(fms.leg.is_some()),
    ];
    let place = Rect::new(area.x, area.y + 12.0, area.w, area.h);
    forms::grid(ui, place, 3, 76.0, tiles);
}
