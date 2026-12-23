//! The active flight plan.

use sim_glass::{Align, ButtonLook, GlassError, MapProjection, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::navdata::{FixRole, NavPoint, ProcedureKind};
use sim3x_avionics::suite::fms::{PlanCommand, PlanPoint, PlanSource};

use super::super::View;
use super::super::act::{Act, Entry, ListId, PointFor, Popup, Tabs, Tool};
use super::super::fields::enroute;
use super::super::forms::{self, Row};
use super::super::painter::Painter;
use super::super::popup::{chooser, limit, procedures_airport};
use super::super::style::{bold, compass, distance, plain};
use super::super::symbols;
use super::chart_frame::{self, Framing};
use super::{layers, map};

/// Height of a row.
const ROW_H: f32 = 54.0;
/// Width of a column of figures.
const COLUMN_W: f32 = 84.0;

/// What a column of figures shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Course,
    Leg,
    Total,
    LegTime,
    TotalTime,
    LegFuel,
    TotalFuel,
    Altitude,
}

const COLUMNS: [(Column, &str); 8] = [
    (Column::Course, "Leg\nDTK"),
    (Column::Leg, "Leg\nDist"),
    (Column::Total, "Total\nDist"),
    (Column::LegTime, "Leg\nETE"),
    (Column::TotalTime, "Total\nETE"),
    (Column::LegFuel, "Leg\nFuel"),
    (Column::TotalFuel, "Fuel\nReqd"),
    (Column::Altitude, "Alt"),
];

/// The two columns shown, chosen as one number so a tab remembers both.
fn columns(view: &View<'_>) -> [usize; 2] {
    let packed = view.state.tab(Tabs::Plan);
    [packed % 8, (packed / 8 + 1) % 8]
}

/// The figures of one leg.
#[derive(Clone, Copy, Default)]
struct Leg {
    course_deg: Option<f64>,
    nm: Option<f64>,
    total_nm: Option<f64>,
}

/// The figures of every leg: a flown one has none, the active one counts from the
/// aircraft, and before the plan is flown all count from its start.
fn legs(suite: &Suite) -> Vec<Leg> {
    let points = &suite.fms.plan.points;
    let active = suite.fms.active_index();
    let variation = suite.flight.variation_deg;
    let mut total = 0.0;
    let mut before: Option<&PlanPoint> = None;
    points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let from = before.replace(point);
            if active.is_some_and(|active| index < active) {
                return Leg::default();
            }
            let guidance = suite.fms.guidance.filter(|_| active == Some(index));
            let between = from.map(|from| {
                let (a, b) = (from.point.at, point.point.at);
                (wrap_360(a.course_deg(b) - variation), a.distance_nm(b))
            });
            let flown = guidance.map(|g| (g.course_deg, g.distance_nm)).or(between);
            total += flown.map_or(0.0, |(_, nm)| nm);
            Leg {
                course_deg: flown.map(|(course, _)| course),
                nm: flown.map(|(_, nm)| nm),
                total_nm: Some(total),
            }
        })
        .collect()
}

fn figure(suite: &Suite, column: Column, leg: Leg, point: &PlanPoint) -> (String, &'static str) {
    let speed = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
    // Before the flight the plan is worked out with the cruise the engine monitor knows.
    let speed = if speed > 30.0 { speed } else { 110.0 };
    let flow = suite.engine.flow_gph(&suite.sensed.engine);
    let flow = flow.filter(|gph| *gph > 2.0).unwrap_or(9.0);
    let blank = || ("____".to_owned(), "");
    let time = |nm: Option<f64>| nm.map_or_else(blank, |nm| (enroute(nm / speed * 3_600.0), ""));
    let fuel =
        |nm: Option<f64>| nm.map_or_else(blank, |nm| (format!("{:.1}", nm / speed * flow), "GAL"));
    let miles = |nm: Option<f64>| nm.map_or_else(blank, |nm| (distance(nm), "NM"));
    match column {
        Column::Course => leg
            .course_deg
            .map_or_else(blank, |deg| (format!("{}°", compass(deg)), "")),
        Column::Leg => miles(leg.nm),
        Column::Total => miles(leg.total_nm),
        Column::LegTime => time(leg.nm),
        Column::TotalTime => time(leg.total_nm),
        Column::LegFuel => fuel(leg.nm),
        Column::TotalFuel => fuel(leg.total_nm),
        Column::Altitude => point.limit.map_or_else(blank, |l| (limit(l), "")),
    }
}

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
    p.map(chart_frame::ground(view.suite, "page", map, range_nm));
    map::under(p, view, &map, range_nm)?;
    map::over(p, view, &map, range_nm)?;
    p.scene(|ui| ui.clip(rect, |ui| chart_frame::chrome(ui, view, &map)))?;
    Ok(Some(map))
}

fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let fms = &suite.fms;
    let chosen = columns(view);
    let (head, rest) = area.split_top(48.0);
    let descent = suite.vnav.path.and_then(|path| path.to_descent_s);
    let vnav = Rect::new(head.x + 4.0, head.y + 2.0, 108.0, 44.0);
    let time = descent.map_or_else(|| "__:__".to_owned(), enroute);
    let look = ButtonLook::default().sized(11.0);
    ui.setting(vnav, "VNAV ETE", &time, look, Act::Open(Popup::Vnav));
    let source = Rect::new(vnav.right() + 6.0, vnav.y, 108.0, 44.0);
    let (name, other) = match fms.source {
        PlanSource::Navigator => ("External", PlanSource::Internal),
        PlanSource::Internal => ("Internal", PlanSource::Navigator),
    };
    let swap = Act::Send(Command::Plan(PlanCommand::Source(other)));
    ui.setting(source, "FPL Source", name, look, swap);
    for (place, column) in chosen.into_iter().enumerate() {
        let x = area.right() - COLUMN_W * (2 - place) as f32;
        let button = Rect::new(x + 2.0, head.y + 2.0, COLUMN_W - 4.0, 44.0);
        let label = COLUMNS.get(column).map_or("", |(_, label)| *label);
        ui.button(button, label, look, pick_column(chosen, place));
    }
    let (rows, foot) = rest.split_bottom(26.0);
    let points = &fms.plan.points;
    let legs = legs(suite);
    let count = points.len() + 1;
    let place = (ListId::Page, rows, ROW_H);
    forms::list(ui, view.state, place, count, |ui, index, cell| {
        let cell = cell.inset(2.0);
        let (Some(point), Some(leg)) = (points.get(index), legs.get(index)) else {
            let button = Rect::new(cell.x + 16.0, cell.y, cell.w - 24.0, cell.h);
            let act = Act::Enter(Entry::Point(PointFor::Insert(points.len())));
            ui.button(button, "Add Waypoint", look.sized(13.0), act);
            return;
        };
        row(ui, view, (cell, index), point, *leg);
    });
    totals(ui, foot, suite, chosen, &legs);
}

/// Offers another figure for a column.
fn pick_column(chosen: [usize; 2], place: usize) -> Act {
    let options = COLUMNS
        .iter()
        .enumerate()
        .map(|(index, (_, label))| {
            let mut columns = chosen;
            if let Some(column) = columns.get_mut(place) {
                *column = index;
            }
            let [first, second] = columns;
            let packed = first + 8 * ((second + 7) % 8);
            let act = Act::All(vec![Act::Close, Act::Tab(Tabs::Plan, packed)]);
            (label.replace('\n', " "), act)
        })
        .collect();
    chooser("Data Field", options)
}

fn row(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    (cell, index): (Rect, usize),
    point: &PlanPoint,
    leg: Leg,
) {
    let suite = view.suite;
    let active = suite.fms.active_index() == Some(index);
    let colour = if active { Theme::MAGENTA } else { Theme::WHITE };
    if active {
        let y = cell.centre().y;
        ui.canvas
            .line(pt(cell.x, y), pt(cell.x + 9.0, y), 2.5, Theme::MAGENTA);
        let head = [
            pt(cell.x + 14.0, y),
            pt(cell.x + 7.0, y - 5.0),
            pt(cell.x + 7.0, y + 5.0),
        ];
        ui.canvas.polygon(&head, Theme::MAGENTA);
    }
    let body = Rect::new(
        cell.x + 16.0,
        cell.y,
        cell.w - 16.0 - COLUMN_W * 2.0,
        cell.h,
    );
    ui.button_body(body, ButtonLook::default());
    symbols::point(
        ui.canvas,
        pt(body.x + 18.0, body.y + 17.0),
        8.0,
        &point.point,
    );
    let role = match point.role {
        FixRole::Initial => " iaf",
        FixRole::Final => " faf",
        FixRole::MissedApproachPoint => " map",
        FixRole::Missed => " mahp",
        FixRole::Enroute => "",
    };
    ui.canvas.runs(
        pt(body.x + 36.0, body.y + 17.0),
        Align::Left,
        &[
            (bold(14.0, colour), &point.point.ident),
            (plain(9.5, Theme::LABEL), role),
        ],
    );
    ui.canvas.text_within(
        pt(body.x + 36.0, body.y + 37.0),
        plain(10.5, Theme::WHITE).left(),
        body.w - 44.0,
        &point.point.name,
    );
    if let Some(at) = point.limit {
        ui.canvas.text(
            pt(body.right() - 8.0, body.y + 17.0),
            bold(10.5, Theme::CYAN).right(),
            &limit(at),
        );
    }
    ui.hit(body, Act::Open(Popup::PlanPoint(index)));
    for (place, column) in columns(view).into_iter().enumerate() {
        let Some((column, _)) = COLUMNS.get(column) else {
            continue;
        };
        let (text, unit) = figure(suite, *column, leg, point);
        let x = cell.right() - COLUMN_W * (1 - place) as f32 - 10.0;
        ui.canvas.runs(
            pt(x, cell.centre().y),
            Align::Right,
            &[(bold(13.0, colour), &text), (bold(8.0, colour), unit)],
        );
    }
}

fn totals(ui: &mut Ui<'_, '_, Act>, foot: Rect, suite: &Suite, chosen: [usize; 2], legs: &[Leg]) {
    ui.canvas.line(
        pt(foot.x, foot.y),
        pt(foot.right(), foot.y),
        1.5,
        Theme::RULE,
    );
    let y = foot.centre().y;
    ui.canvas.text(
        pt(foot.x + foot.w * 0.35, y),
        bold(13.0, Theme::WHITE),
        "Total",
    );
    let Some(last) = suite.fms.plan.points.last() else {
        return;
    };
    let nm = legs.last().and_then(|leg| leg.total_nm);
    let whole = Leg {
        course_deg: None,
        nm,
        total_nm: nm,
    };
    for (place, column) in chosen.into_iter().enumerate() {
        let column = COLUMNS.get(column).map(|(column, _)| *column);
        let Some(column) = column.filter(|c| !matches!(c, Column::Course | Column::Altitude))
        else {
            continue;
        };
        let (text, unit) = figure(suite, column, whole, last);
        let x = foot.right() - COLUMN_W * (1 - place) as f32 - 10.0;
        ui.canvas.runs(
            pt(x, y),
            Align::Right,
            &[
                (bold(13.0, Theme::WHITE), &text),
                (bold(8.0, Theme::WHITE), unit),
            ],
        );
    }
}

/// The next points of the plan in a small window: identifier, distance and time.
pub(crate) fn brief(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let speed = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
    let points = suite.fms.ahead();
    let direct = suite.fms.leg.iter().map(|leg| &leg.to);
    let direct = direct.filter(|_| points.is_empty());
    let shown: Vec<&NavPoint> = points.iter().chain(direct).map(|p| &p.point).collect();
    if shown.is_empty() {
        forms::nothing(ui, area, "No Flight Plan");
        return;
    }
    let mut sums = suite.fms.cumulative(speed);
    if let (true, Some(guidance)) = (sums.is_empty(), suite.fms.guidance) {
        sums.push((guidance.distance_nm, guidance.ete_s));
    }
    let rows = (area.h / 30.0) as usize;
    for (index, (point, (nm, time))) in shown.iter().zip(sums).take(rows).enumerate() {
        let colour = if index == 0 {
            Theme::MAGENTA
        } else {
            Theme::WHITE
        };
        let y = area.y + 15.0 + index as f32 * 30.0;
        let style = bold(12.5, colour);
        ui.canvas
            .text(pt(area.x + 8.0, y), style.left(), &point.ident);
        ui.canvas.runs(
            pt(area.x + area.w * 0.66, y),
            Align::Right,
            &[(style, &distance(nm)), (style.sized(8.0), "NM")],
        );
        let time = time.map_or_else(|| "__:__".to_owned(), enroute);
        ui.canvas
            .text(pt(area.right() - 8.0, y), style.right(), &time);
    }
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let fms = &view.suite.fms;
    let plan =
        |name: &str, command| Row::Button(name.to_owned(), Act::SendClose(Command::Plan(command)));
    let sure = |name: &str, question: &str, command| {
        let act = Act::Instead(Popup::Confirm {
            question: question.to_owned(),
            act: Box::new(Act::Send(Command::Plan(command))),
        });
        Row::Button(name.to_owned(), act)
    };
    let mut rows = Vec::new();
    if let Some(airport) = procedures_airport(view) {
        rows.push(Row::Button(
            "Select Approach".to_owned(),
            Act::Instead(Popup::Procedures {
                airport,
                kind: ProcedureKind::Approach,
            }),
        ));
    }
    if fms.approach().is_some() {
        rows.push(plan("Activate Approach", PlanCommand::ActivateApproach));
        rows.push(plan("Activate Vectors", PlanCommand::VectorsToFinal));
        rows.push(plan(
            "Activate Missed Approach",
            PlanCommand::MissedApproach,
        ));
        let approach = ProcedureKind::Approach;
        rows.push(plan(
            "Remove Approach",
            PlanCommand::RemoveProcedure(approach),
        ));
    }
    if !fms.plan.points.is_empty() {
        rows.push(plan("Save Copy", PlanCommand::Store(None)));
        if fms.approach().is_none() {
            let question = "Invert the active flight plan?";
            rows.push(sure("Invert", question, PlanCommand::Invert));
        }
        rows.push(plan("Resume Flight Plan", PlanCommand::CancelDirect));
        rows.push(plan("Stop Navigation", PlanCommand::StopNavigation));
        let question = "Delete the active flight plan?";
        rows.push(sure("Delete Flight Plan", question, PlanCommand::Clear));
    }
    rows.push(Row::Button(
        "Flight Plan List".to_owned(),
        Act::Instead(Popup::Tool(Tool::StoredPlans)),
    ));
    rows
}
