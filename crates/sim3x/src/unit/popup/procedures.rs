//! Choosing a departure, an arrival or an approach.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::{ApproachGuidance, FixRole, ProcedureFix, ProcedureKind};
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit, PlanSource, StoredCommand};

use super::super::View;
use super::super::act::{Act, Entry, ListId, PointFor, Popup, Tabs};
use super::super::forms::{self, Tile};
use super::super::planning::Worked;
use super::super::style::{bold, plain};

const KINDS: [(ProcedureKind, &str); 3] = [
    (ProcedureKind::Approach, "Approach"),
    (ProcedureKind::Arrival, "Arrival"),
    (ProcedureKind::Departure, "Departure"),
];

/// The best guidance an approach has, as it is written.
pub(crate) const fn guidance(guidance: ApproachGuidance) -> &'static str {
    match guidance {
        ApproachGuidance::Lpv => "LPV",
        ApproachGuidance::LnavVnav => "LNAV/VNAV",
        ApproachGuidance::LnavPlusV => "LNAV+V",
        ApproachGuidance::Lnav => "LNAV",
        ApproachGuidance::Ils => "ILS",
        ApproachGuidance::Localizer => "LOC",
        ApproachGuidance::Vor => "VOR",
        ApproachGuidance::Ndb => "NDB",
        ApproachGuidance::Visual => "VISUAL",
    }
}

/// The procedures of a kind at an airport.
pub(super) fn list(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    window: Rect,
    airport: &str,
    kind: ProcedureKind,
) {
    let inside = ui.window(window, "Procedures", Some(Act::Nothing));
    let (top, inside) = inside.split_top(50.0);
    let detail = view.cache.detail(airport);
    let named = detail.map_or("", |detail| detail.airport.point.name.as_str());
    let look = ButtonLook::default().sized(13.0).coloured(Theme::CYAN);
    let button = Rect::new(top.x, top.y, top.w, 44.0);
    let other = Act::Enter(Entry::Point(PointFor::Procedures(kind)));
    ui.button(button, &format!("{airport}  {named}"), look, other);
    let (bar, body) = inside.split_top(50.0);
    let tiles = KINDS
        .map(|(each, name)| {
            let popup = Popup::Procedures {
                airport: airport.to_owned(),
                kind: each,
            };
            Tile::new(name, Act::Instead(popup)).selected(each == kind)
        })
        .to_vec();
    forms::grid(ui, bar, 3, 42.0, tiles);
    let loaded = view.suite.fms.plan.procedure(kind);
    let body = super::footer(ui, body, loaded_tiles(kind, loaded.is_some()));
    let heads: Vec<_> = detail
        .map(|detail| {
            detail
                .procedures
                .iter()
                .filter(|p| p.kind == kind)
                .collect()
        })
        .unwrap_or_default();
    if heads.is_empty() {
        forms::nothing(ui, body, "No procedures available");
        return;
    }
    let place = (ListId::Popup, body, 48.0);
    forms::list(ui, view.state, place, heads.len(), |ui, index, cell| {
        let Some(head) = heads.get(index) else { return };
        let cell = cell.inset(2.0);
        let lit = loaded.is_some_and(|l| l.key == head.key && l.airport == airport);
        ui.button_body(cell, ButtonLook::default().selected(lit));
        let y = cell.centre().y;
        ui.canvas.text_within(
            pt(cell.x + 12.0, y),
            bold(13.5, Theme::WHITE).left(),
            cell.w - 130.0,
            &head.title,
        );
        if kind == ProcedureKind::Approach {
            ui.canvas.text(
                pt(cell.right() - 12.0, y),
                plain(11.5, Theme::GREEN).right(),
                guidance(head.guidance),
            );
        }
        let popup = Popup::Procedure {
            airport: airport.to_owned(),
            key: head.key.clone(),
        };
        ui.hit(cell, Act::Open(popup));
    });
}

/// What can be done with the procedure of a kind that is in the active plan.
fn loaded_tiles(kind: ProcedureKind, has: bool) -> Vec<Tile> {
    let remove = PlanCommand::Edit(PlanEdit::RemoveProcedure(kind));
    let remove = Act::Send(Command::Plan(remove));
    let mut foot = vec![Tile::new("Remove\nLoaded", remove).enabled(has)];
    if kind == ProcedureKind::Approach {
        let plan = |command| Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll]);
        let acts = [
            ("Activate\nApproach", PlanCommand::ActivateApproach),
            ("Activate\nVectors", PlanCommand::VectorsToFinal),
            ("Activate\nMissed", PlanCommand::MissedApproach),
        ];
        let tiles = acts.map(|(name, command)| Tile::new(name, plan(command)).enabled(has));
        foot.extend(tiles);
    }
    foot
}

/// The buttons that load a procedure into the plan being worked on. The active plan takes
/// one only while the external navigator steers.
fn loading(
    view: &View<'_>,
    [airport, key]: [&str; 2],
    transition: Option<String>,
    approach: bool,
) -> Vec<Tile> {
    let external = view.suite.fms.source == PlanSource::Navigator;
    let load = |activate| {
        let (airport, key, transition) = (airport.to_owned(), key.to_owned(), transition.clone());
        let command = match view.state.worked_on() {
            Worked::Active => PlanCommand::Load {
                airport,
                key,
                transition,
                activate,
            },
            Worked::Stored(index) => PlanCommand::Stored(StoredCommand::Load {
                index,
                airport,
                key,
                transition,
            }),
        };
        Act::All(vec![Act::Send(Command::Plan(command)), Act::CloseAll])
    };
    match (view.state.worked_on(), approach) {
        (Worked::Stored(_), true) => vec![Tile::new("Select\nApproach", load(false))],
        (Worked::Stored(_), false) => vec![Tile::new("Load", load(false))],
        (Worked::Active, true) => vec![
            Tile::new("Load\nApproach", load(false)).enabled(external),
            Tile::new("Activate\nApproach", load(true)).enabled(external),
        ],
        (Worked::Active, false) => vec![Tile::new("Load", load(false)).enabled(external)],
    }
}

/// One procedure: its transitions, its fixes and loading it.
pub(super) fn one(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    window: Rect,
    airport: &str,
    key: &str,
) {
    let detail = view.cache.detail(airport);
    let head = detail.and_then(|detail| detail.procedures.iter().find(|p| p.key == key));
    let Some(head) = head else {
        let inside = ui.window(window, "Procedure", Some(Act::Nothing));
        forms::nothing(ui, inside, "Not in the database");
        return;
    };
    let title = format!("{airport}  {}", head.title);
    let inside = ui.window(window, &title, Some(Act::Nothing));
    let approach = head.kind == ProcedureKind::Approach;
    // The first choice of an approach is vectors to its final course.
    let mut names = head.transitions.clone();
    if approach || names.is_empty() {
        names.insert(0, if approach { "VECTORS" } else { "NONE" }.to_owned());
    }
    let chosen = view.state.tab(Tabs::Procedures).min(names.len() - 1);
    let transition = names
        .get(chosen)
        .filter(|name| !matches!(name.as_str(), "VECTORS" | "NONE"))
        .cloned();
    let external = view.suite.fms.source == PlanSource::Navigator;
    let foot = loading(view, [airport, key], transition.clone(), approach);
    let mut body = super::footer(ui, inside, foot);
    if !external && view.state.worked_on() == Worked::Active {
        let (rest, note) = body.split_bottom(24.0);
        let words = "Set FPL Source to External to load a procedure";
        ui.lines(note, words, plain(12.0, Theme::YELLOW));
        body = rest;
    }
    let (top, fixes) = body.split_top(64.0);
    let options = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let act = Act::All(vec![Act::Close, Act::Tab(Tabs::Procedures, index)]);
            (name.clone(), act)
        })
        .collect();
    let shown = names.get(chosen).cloned().unwrap_or_default();
    let pick = Tile::new("Transition", super::options::chooser("Transition", options)).value(shown);
    forms::grid(
        ui,
        Rect::new(top.x, top.y, top.w, 54.0),
        1,
        54.0,
        vec![pick],
    );
    let legs = view.db.procedure(airport, key, transition.as_deref());
    path(ui, view, fixes, &legs);
}

/// The fixes of a procedure, in order.
fn path(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, legs: &[ProcedureFix]) {
    let place = (ListId::Popup, area, 32.0);
    forms::list(ui, view.state, place, legs.len(), |ui, index, cell| {
        let Some(leg) = legs.get(index) else { return };
        let y = cell.centre().y;
        let role = match leg.role {
            FixRole::Initial => "iaf",
            FixRole::Final => "faf",
            FixRole::MissedApproachPoint => "map",
            FixRole::Missed => "missed",
            FixRole::Enroute => "",
        };
        ui.canvas.runs(
            pt(cell.x + 12.0, y),
            sim_glass::Align::Left,
            &[
                (bold(13.0, Theme::WHITE), &leg.point.ident),
                (plain(10.0, Theme::LABEL), "  "),
                (plain(10.0, Theme::LABEL), role),
            ],
        );
        if let Some(limit) = leg.limit {
            let text = super::plan::limit(limit);
            let right = pt(cell.right() - 12.0, y);
            ui.canvas
                .text(right, bold(12.0, Theme::WHITE).right(), &text);
        }
    });
}
