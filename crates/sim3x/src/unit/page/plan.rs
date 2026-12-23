//! The active flight plan.

use sim_glass::{GlassError, MapProjection, Rect, Theme, Ui};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit, PlanSource, StoredCommand};

use super::super::View;
use super::super::act::{Act, DraftAct, Entry, ListId, PlanWindow, Popup, Tool};
use super::super::fields::enroute;
use super::super::forms::{Row, Tile};
use super::super::painter::Painter;
use super::super::popup::procedures_airport;
use super::chart_frame::{self, Framing};
use super::{layers, map};

pub(super) mod on_map;
mod rows;

pub(crate) use rows::{Listed, draw as plan_list, of_approach};

/// The page.
pub(super) fn draw(
    p: &mut Painter<'_>,
    view: &View<'_>,
    area: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let (picture, below) = area.split_top(area.h * 0.36);
    let map = map_above(p, view, picture)?;
    p.scene(|ui| {
        ui.canvas.fill(below, Theme::PANEL);
        list(ui, view, below.inset(4.0));
    })?;
    Ok(map)
}

fn map_above(
    p: &mut Painter<'_>,
    view: &View<'_>,
    rect: Rect,
) -> Result<Option<MapProjection>, GlassError> {
    let range_nm = view.state.map.range_nm();
    let framing = Framing {
        rect,
        range_nm,
        ahead: false,
    };
    let Some(map) = chart_frame::frame(view.suite, &view.state.map, framing) else {
        p.scene(|ui| layers::no_position(ui.canvas, rect))?;
        return Ok(None);
    };
    p.map(chart_frame::ground(view, "page", map));
    map::under(p, view, &map)?;
    map::over(p, view, &map)?;
    p.scene(|ui| ui.clip(rect, |ui| chart_frame::chrome(ui, view, &map)))?;
    Ok(Some(map))
}

fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let descent = suite.vnav.path.and_then(|path| path.to_descent_s);
    let time = descent.map_or_else(|| "__:__".to_owned(), enroute);
    let vnav = Tile::new("VNAV ETE", Act::Open(Popup::Vnav)).value(time);
    let buttons = vec![vnav, source(view)];
    let listed = Listed::active(suite);
    plan_list(ui, view, (ListId::Page, area), &listed, buttons);
}

/// Which navigator's plan steers, and changing to the other.
pub(crate) fn source(view: &View<'_>) -> Tile {
    let (name, other) = match view.suite.fms.source {
        PlanSource::Navigator => ("External", PlanSource::Internal),
        PlanSource::Internal => ("Internal", PlanSource::Navigator),
    };
    let swap = Act::Send(Command::Plan(PlanCommand::Source(other)));
    Tile::new("FPL Source", swap).value(name)
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let fms = &view.suite.fms;
    let plan =
        |name: &str, command| Row::Button(name.to_owned(), Act::SendClose(Command::Plan(command)));
    let mut rows = Vec::new();
    if let Some(airport) = procedures_airport(view) {
        let approaches = Popup::Procedures {
            airport,
            kind: ProcedureKind::Approach,
        };
        rows.push(Row::Button(
            "Select Approach".to_owned(),
            Act::Instead(approaches),
        ));
    }
    rows.push(Row::Button(
        "Edit on Map".to_owned(),
        Act::Draft(DraftAct::Begin),
    ));
    rows.extend(approach_rows(view));
    if !fms.plan.points.is_empty() {
        let save = PlanCommand::Stored(StoredCommand::Save(None));
        rows.push(plan("Save Copy", save));
        if fms.approach().is_none() {
            let act = Act::Edit(PlanEdit::Invert);
            rows.push(Row::sure("Invert", "Invert the active flight plan?", act));
        }
    }
    rows.extend(course_hold(view));
    if fms.leg.is_some() {
        rows.push(plan("Resume Flight Plan", PlanCommand::CancelDirect));
        rows.push(plan("Stop Navigation", PlanCommand::Clear));
    }
    rows.push(Row::Button(
        "Flight Plan List".to_owned(),
        Act::Instead(Popup::Tool(Tool::StoredPlans)),
    ));
    rows
}

/// Holding a course through the waypoint flown to. The course on a final approach is not the
/// pilot's to choose.
fn course_hold(view: &View<'_>) -> Option<Row> {
    let fms = &view.suite.fms;
    let name = match fms.obs_deg {
        Some(_) => "OBS Course",
        None if fms.guidance.is_some() && !fms.on_vectors() => "Set OBS and Hold",
        None => return None,
    };
    // The keypad takes the menu's place.
    let enter = Act::All(vec![Act::Close, Act::Enter(Entry::Obs)]);
    Some(Row::Button(name.to_owned(), enter))
}

/// What the menu offers for the approach in the plan: once it is flown vectors, with a
/// lamp that tells when they are, and before that a window of its own.
fn approach_rows(view: &View<'_>) -> Vec<Row> {
    let fms = &view.suite.fms;
    let Some(loaded) = fms.approach() else {
        return Vec::new();
    };
    let send = |command| Act::Send(Command::Plan(command));
    let first = if fms.on_vectors() {
        let cancel = send(PlanCommand::ActivateApproach);
        Row::Lamp("Cancel Vectors-to-Final".to_owned(), true, cancel)
    } else if fms.approach_active() {
        Row::Lamp(
            "Vectors".to_owned(),
            false,
            send(PlanCommand::VectorsToFinal),
        )
    } else {
        Row::Button(
            format!("{} {}", loaded.airport, loaded.title),
            Act::Instead(Popup::Plan(PlanWindow::Approach)),
        )
    };
    let missed = PlanCommand::MissedApproach;
    let remove = PlanEdit::RemoveProcedure(ProcedureKind::Approach);
    vec![
        first,
        Row::Button(
            "Activate Missed Approach".to_owned(),
            Act::SendClose(Command::Plan(missed)),
        ),
        Row::Button(
            "Remove Approach".to_owned(),
            Act::SendClose(Command::Plan(PlanCommand::Edit(remove))),
        ),
    ]
}
