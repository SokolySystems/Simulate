//! A flight plan as a list: its points, two columns of figures about every leg, and their
//! sums. The active plan and those in memory look alike.

use sim_glass::{Align, ButtonLook, Point, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::navdata::{FixRole, ProcedureKind};
use sim3x_avionics::suite::fms::{FlightPlan, PlanPoint, PointOrigin};

use super::super::super::View;
use super::super::super::act::{Act, Entry, ListId, NumberFor, PlanWindow, PointFor, Popup, Tabs};
use super::super::super::fields::{enroute, to_magnetic};
use super::super::super::forms;
use super::super::super::popup::{chooser, limit};
use super::super::super::style::{bold, compass, distance, plain};
use super::super::super::symbols::{self, Ground};

/// Height of a row.
const ROW_H: f32 = 54.0;
/// Width of a column of figures.
const COLUMN_W: f32 = 84.0;
/// Width of the margin the arrow of the active leg stands in.
const MARGIN_W: f32 = 26.0;
/// Height of the strip of buttons over the list.
const HEAD_H: f32 = 48.0;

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

/// The figures of one leg.
#[derive(Clone, Copy, Default)]
struct Leg {
    /// True, as all courses are until they are lettered.
    course_deg: Option<f64>,
    nm: Option<f64>,
    total_nm: Option<f64>,
}

/// A flight plan and what its figures are worked out with.
pub(crate) struct Listed<'a> {
    plan: &'a FlightPlan,
    /// Place of the point the active leg ends at.
    active: Option<usize>,
    /// That leg is the final course, flown to from vectors.
    vectors: bool,
    speed_kt: Option<f64>,
    flow_gph: Option<f64>,
    /// The plan's own speed and fuel flow are what counts, and can be changed.
    planned: bool,
    legs: Vec<Leg>,
}

impl<'a> Listed<'a> {
    /// The active plan: on the ground worked out with what the pilot planned, in the air
    /// with what is measured.
    pub(crate) fn active(suite: &'a Suite) -> Self {
        let fms = &suite.fms;
        let grounded = suite.sensed.on_ground;
        let (speed_kt, flow_gph) = if grounded {
            (fms.plan.speed_kt, fms.plan.fuel_gph)
        } else {
            let speed = suite.sensed.gps.map(|fix| fix.ground_speed_kt);
            let flow = suite.engine.flow_gph(&suite.sensed.engine);
            (speed, flow.or(fms.plan.fuel_gph))
        };
        let guided = fms.guidance.map(|g| (g.course_deg, g.distance_nm));
        Self {
            plan: &fms.plan,
            active: fms.active_index(),
            vectors: fms.on_vectors(),
            speed_kt: speed_kt.filter(|kt| *kt >= 1.0),
            flow_gph: flow_gph.filter(|gph| *gph > 0.0),
            planned: grounded,
            legs: legs(&fms.plan, fms.active_index(), guided),
        }
    }

    /// A plan in memory.
    pub(crate) fn stored(plan: &'a FlightPlan) -> Self {
        Self {
            plan,
            active: None,
            vectors: false,
            speed_kt: plan.speed_kt,
            flow_gph: plan.fuel_gph,
            planned: true,
            legs: legs(plan, None, None),
        }
    }

    fn figure(
        &self,
        suite: &Suite,
        column: Column,
        leg: Leg,
        point: Option<&PlanPoint>,
    ) -> (String, &'static str) {
        let hours = |nm: Option<f64>| nm.zip(self.speed_kt).map(|(nm, speed)| nm / speed);
        let time = |nm| {
            let time = hours(nm).map(|hours| enroute(hours * 3_600.0));
            (time.unwrap_or_else(|| "__:__".to_owned()), "")
        };
        let fuel = |nm| {
            let gallons = hours(nm).zip(self.flow_gph).map(|(h, flow)| h * flow);
            let gallons = gallons.map(|gallons| format!("{gallons:.1}"));
            (gallons.unwrap_or_else(|| "__._".to_owned()), "GAL")
        };
        let miles = |nm: Option<f64>| {
            let nm = nm.map_or_else(|| "__._".to_owned(), distance);
            (nm, "NM")
        };
        match column {
            Column::Course => {
                let course = leg.course_deg.map(|deg| compass(to_magnetic(suite, deg)));
                (course.unwrap_or_else(|| "___".to_owned()), "°M")
            }
            Column::Leg => miles(leg.nm),
            Column::Total => miles(leg.total_nm),
            Column::LegTime => time(leg.nm),
            Column::TotalTime => time(leg.total_nm),
            Column::LegFuel => fuel(leg.nm),
            Column::TotalFuel => fuel(leg.total_nm),
            Column::Altitude => {
                let at = point.and_then(|point| point.limit).map(limit);
                (at.unwrap_or_else(|| "____".to_owned()), "")
            }
        }
    }
}

/// The figures of every leg: a flown one has none, the active one counts from the
/// aircraft, and without one all count from the start of the plan.
fn legs(plan: &FlightPlan, active: Option<usize>, guided: Option<(f64, f64)>) -> Vec<Leg> {
    let mut total = 0.0;
    let mut before: Option<&PlanPoint> = None;
    plan.points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let from = before.replace(point);
            if active.is_some_and(|active| index < active) {
                return Leg::default();
            }
            let between = from.map(|from| {
                let (a, b) = (from.point.at, point.point.at);
                (a.course_deg(b), a.distance_nm(b))
            });
            let flown = guided.filter(|_| active == Some(index)).or(between);
            total += flown.map_or(0.0, |(_, nm)| nm);
            Leg {
                course_deg: flown.map(|(course, _)| course),
                nm: flown.map(|(_, nm)| nm),
                total_nm: flown.map(|_| total),
            }
        })
        .collect()
}

/// Draws the plan. `buttons` are what stands at the left over the list.
pub(crate) fn draw(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    (id, area): (ListId, Rect),
    listed: &Listed<'_>,
    buttons: Vec<forms::Tile>,
) {
    let chosen = columns(view);
    let (head, rest) = area.split_top(HEAD_H);
    let mut left = buttons;
    if listed.planned {
        left.extend(planned(listed.plan));
    }
    let room = Rect::new(
        head.x,
        head.y + 2.0,
        head.w - COLUMN_W * 2.0 - 6.0,
        HEAD_H - 4.0,
    );
    let count = left.len().max(4);
    forms::grid(ui, room, count, room.h, left);
    let look = ButtonLook::default().sized(11.0);
    for (place, column) in chosen.into_iter().enumerate() {
        let x = area.right() - COLUMN_W * (2 - place) as f32;
        let button = Rect::new(x + 2.0, head.y + 2.0, COLUMN_W - 4.0, HEAD_H - 4.0);
        let label = COLUMNS.get(column).map_or("", |(_, label)| *label);
        ui.button(button, label, look, pick_column(chosen, place));
    }
    let (rows, foot) = rest.split_bottom(26.0);
    let points = &listed.plan.points;
    let place = (id, rows, ROW_H);
    forms::list(
        ui,
        view.state,
        place,
        points.len() + 1,
        |ui, index, cell| {
            let cell = cell.inset(2.0);
            if let Some(point) = points.get(index) {
                row(ui, view, (cell, index), point, listed);
                return;
            }
            let button = Rect::new(cell.x + MARGIN_W, cell.y, cell.w - MARGIN_W - 4.0, cell.h);
            let act = Act::Enter(Entry::Point(PointFor::Insert(points.len())));
            ui.button(button, "Add Waypoint", look.sized(13.0), act);
        },
    );
    totals(ui, foot, view.suite, chosen, listed);
}

/// The speed and the fuel flow the pilot plans with.
fn planned(plan: &FlightPlan) -> [forms::Tile; 2] {
    let fuel = plan.fuel_gph.map(|gph| format!("{gph:.1}"));
    let speed = plan.speed_kt.map(|kt| format!("{kt:.0}"));
    let tile = |name, value: Option<String>, (blank, unit), number| {
        let value = value.unwrap_or_else(|| String::from(blank));
        let mut tile = forms::Tile::new(name, Act::Enter(Entry::Number(number)));
        tile.look = tile.look.sized(11.0);
        tile.value(format!("{value} {unit}"))
    };
    [
        tile("Plan Fuel", fuel, ("__._", "GPH"), NumberFor::PlanFuel),
        tile("Plan Spd", speed, ("___", "KT"), NumberFor::PlanSpeed),
    ]
}

/// What a point is for in its approach.
const fn role(role: FixRole) -> &'static str {
    match role {
        FixRole::Initial => "  IA",
        FixRole::Final => "  FA",
        FixRole::MissedApproachPoint => "  MA",
        FixRole::Missed => "  MH",
        FixRole::Enroute => "",
    }
}

/// The name of a point, or for one of a procedure the name of that.
fn named(plan: &FlightPlan, point: &PlanPoint) -> String {
    let loaded = match point.origin {
        PointOrigin::Procedure(kind) => plan.procedure(kind),
        _ => None,
    };
    loaded.map_or_else(
        || point.point.name.clone(),
        |loaded| format!("{} - {}", loaded.airport, loaded.title),
    )
}

/// The arrow at the active leg, with the letters of a final course flown from vectors.
fn marker(ui: &mut Ui<'_, '_, Act>, at: Point, vectors: bool) {
    let tail = if vectors {
        for (letter, down) in [("V", -11.0), ("T", 0.0), ("F", 11.0)] {
            let place = pt(at.x + 5.0, at.y + down);
            ui.canvas.text(place, bold(9.5, Theme::WHITE), letter);
        }
        at.x + 14.0
    } else {
        ui.canvas.line(
            pt(at.x + 4.0, at.y),
            pt(at.x + 14.0, at.y),
            3.0,
            Theme::MAGENTA,
        );
        at.x + 12.0
    };
    let head = [
        pt(at.x + 22.0, at.y),
        pt(tail, at.y - 6.0),
        pt(tail, at.y + 6.0),
    ];
    ui.canvas.polygon(&head, Theme::MAGENTA);
}

fn row(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    (cell, index): (Rect, usize),
    point: &PlanPoint,
    listed: &Listed<'_>,
) {
    let active = listed.active == Some(index);
    if active {
        marker(ui, pt(cell.x, cell.centre().y), listed.vectors);
    }
    let body = Rect::new(
        cell.x + MARGIN_W,
        cell.y,
        cell.w - MARGIN_W - COLUMN_W * 2.0,
        cell.h,
    );
    ui.button_body(body, ButtonLook::default());
    let place = (pt(body.x + 18.0, body.y + 17.0), 8.0);
    symbols::known(ui.canvas, view.db, place, &point.point, Ground::Coloured);
    let name = bold(14.0, if active { Theme::MAGENTA } else { Theme::CYAN });
    ui.canvas.runs(
        pt(body.x + 36.0, body.y + 17.0),
        Align::Left,
        &[
            (name, &point.point.ident),
            (name.sized(10.5), role(point.role)),
        ],
    );
    ui.canvas.text_within(
        pt(body.x + 36.0, body.y + 37.0),
        plain(10.5, Theme::WHITE).left(),
        body.w - 44.0,
        &named(listed.plan, point),
    );
    if let Some(at) = point.limit {
        let right = pt(body.right() - 8.0, body.y + 17.0);
        let style = bold(10.5, Theme::CYAN).right();
        ui.canvas.text(right, style, &limit(at));
    }
    ui.hit(body, Act::Open(Popup::Plan(PlanWindow::Point(index))));
    let colour = if active { Theme::MAGENTA } else { Theme::WHITE };
    let leg = listed.legs.get(index).copied().unwrap_or_default();
    for (place, column) in columns(view).into_iter().enumerate() {
        if let Some((column, _)) = COLUMNS.get(column) {
            let shown = listed.figure(view.suite, *column, leg, Some(point));
            let x = cell.right() - COLUMN_W * (1 - place) as f32 - 8.0;
            let at = pt(x, cell.centre().y);
            forms::measured(ui, at, bold(13.0, colour), (&shown.0, shown.1));
        }
    }
}

fn totals(
    ui: &mut Ui<'_, '_, Act>,
    foot: Rect,
    suite: &Suite,
    chosen: [usize; 2],
    listed: &Listed<'_>,
) {
    let (left, right) = (pt(foot.x, foot.y), pt(foot.right(), foot.y));
    ui.canvas.line(left, right, 1.5, Theme::RULE);
    let y = foot.centre().y;
    let style = bold(13.0, Theme::WHITE);
    ui.canvas
        .text(pt(foot.x + foot.w * 0.35, y), style, "Total");
    let Some(nm) = listed.legs.last().map(|leg| leg.total_nm) else {
        return;
    };
    let whole = Leg {
        course_deg: None,
        nm,
        total_nm: nm,
    };
    for (place, column) in chosen.into_iter().enumerate() {
        let column = COLUMNS.get(column).map(|(column, _)| *column);
        let sums = |c: &Column| !matches!(c, Column::Course | Column::Altitude);
        if let Some(column) = column.filter(sums) {
            let shown = listed.figure(suite, column, whole, None);
            let x = foot.right() - COLUMN_W * (1 - place) as f32 - 8.0;
            forms::measured(ui, pt(x, y), style, (&shown.0, shown.1));
        }
    }
}

/// Whether `point` belongs to the approach.
pub(crate) fn of_approach(point: &PlanPoint) -> bool {
    point.origin == PointOrigin::Procedure(ProcedureKind::Approach)
}
