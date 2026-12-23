//! Where the aircraft is, how it is known, and fields of the pilot's choosing.

mod satellites;

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::sensed::GpsFix;
use sim3x_avionics::suite::receiver::GpsCommand;
use sim3x_avionics::suite::timers::TimerCommand;

use super::super::View;
use super::super::act::{Act, Choices, Entry, PointFor, Popup, Tabs, Tool};
use super::super::fields;
use super::super::forms::{self, Row};
use super::super::popup::mark_here;
use super::super::position::written;
use super::super::style::{bold, compass, distance};
use super::super::symbols;

/// The eight points of the compass, from north.
const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// The kinds of landmark the present position can be given from, and their names.
const LANDMARKS: [(&str, Option<PointKind>); 7] = [
    ("Automatic", None),
    ("Airport", Some(PointKind::Airport)),
    ("VOR", Some(PointKind::Vor)),
    ("NDB", Some(PointKind::Ndb)),
    ("Intersection", Some(PointKind::Fix)),
    ("City", Some(PointKind::City)),
    ("Waypoint", Some(PointKind::User)),
];

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let (head, rest) = area.inset(6.0).split_top(156.0);
    position(ui, view, head);
    let names = ["Satellite Status", "Data Fields"];
    let body = forms::tabs(ui, view.state, rest, Tabs::Info, &names);
    if view.state.tab(Tabs::Info) == 0 {
        satellites::draw(ui, view.suite, body);
    } else {
        data_fields(ui, view.suite, body);
    }
}

/// Asks whether to store the present position, then offers to name it.
fn mark(view: &View<'_>, fix: GpsFix) -> Popup {
    let store = Act::All(vec![
        mark_here(view, fix.at),
        Act::Open(Popup::Tool(Tool::Marked)),
    ]);
    Popup::asking("Store a waypoint at the present position?", store)
}

fn position(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let suite = view.suite;
    let top = pt(area.centre().x, area.y + 14.0);
    ui.canvas
        .text(top, bold(14.0, Theme::WHITE), "Current Position");
    let box_at = Rect::new(area.x + 8.0, area.y + 30.0, area.w * 0.46, 58.0);
    ui.button_body(box_at, ButtonLook::default());
    let right = pt(area.right() - 10.0, box_at.y + 14.0);
    let (label, value) = (bold(12.0, Theme::WHITE), bold(15.0, Theme::WHITE));
    let Some(fix) = suite.sensed.gps else {
        ui.lines(box_at, "___°__.___'\n___°__.___'", value);
        let accuracy = [(label, "Accuracy   "), (value, "____"), (label, " FT")];
        ui.canvas.runs(right, Align::Right, &accuracy);
        return;
    };
    ui.lines(
        box_at,
        &written(fix.at, suite.settings.position).join("\n"),
        value,
    );
    ui.hit(box_at, Act::Open(mark(view, fix)));
    let accuracy = format!("{:.0}", fix.accuracy_ft);
    let accuracy = [(label, "Accuracy   "), (value, &accuracy), (label, " FT")];
    ui.canvas.runs(right, Align::Right, &accuracy);
    if let Some(landmark) = &view.cache.landmark {
        let below = Rect::new(area.x + 10.0, box_at.bottom() + 4.0, area.w - 20.0, 56.0);
        from_landmark(ui, suite, fix, landmark, below);
    }
}

/// The present position as it lies from a landmark.
fn from_landmark(
    ui: &mut Ui<'_, '_, Act>,
    suite: &Suite,
    fix: GpsFix,
    landmark: &NavPoint,
    area: Rect,
) {
    let named = if landmark.name.is_empty() || landmark.name == landmark.ident {
        landmark.ident.clone()
    } else if landmark.kind == PointKind::City {
        landmark.name.clone()
    } else {
        format!("{} ({})", landmark.name, landmark.ident)
    };
    let title = format!("From {named}:");
    let style = bold(13.0, Theme::WHITE).left();
    ui.canvas
        .text_within(pt(area.x, area.y + 12.0), style, area.w, &title);
    let y = area.y + 38.0;
    symbols::point(ui.canvas, pt(area.x + 14.0, y), 11.0, landmark);
    let course = landmark.at.course_deg(fix.at);
    let toward = (wrap_360(course + 22.5) / 45.0) as usize;
    let far = distance(landmark.at.distance_nm(fix.at));
    let bearing = compass(course - suite.flight.variation_deg);
    let toward = POINTS.get(toward).copied().unwrap_or("N");
    ui.canvas.runs(
        pt(area.x + 42.0, y),
        Align::Left,
        &[(style, &far), (style.sized(9.0), "NM")],
    );
    ui.canvas.text(pt(area.x + 150.0, y), style, toward);
    let bearing = format!("{bearing}°");
    ui.canvas.text(pt(area.x + 210.0, y), style, &bearing);
}

fn data_fields(ui: &mut Ui<'_, '_, Act>, suite: &Suite, area: Rect) {
    let chosen = &suite.settings.info_fields.0;
    let rows = chosen.len().div_ceil(2).max(1);
    let tall = (area.h / rows as f32).min(84.0);
    let grid = Rect::new(area.x, area.y, area.w, tall * rows as f32);
    for (index, field) in chosen.iter().enumerate() {
        let cell = grid.cell([2, rows], [index % 2, index / 2], 6.0);
        let shown = fields::value(suite, *field);
        let value = format!("{} {}", shown.text, shown.unit);
        let look = ButtonLook::default().sized(14.0);
        let act = Act::Open(Popup::InfoField(index));
        ui.setting(cell, field.title(), value.trim(), look, act);
    }
}

/// Where the receiver is to look for the satellites that should be over the aircraft.
fn new_location() -> Popup {
    let automatic = Act::SendClose(Command::Gps(GpsCommand::Automatic));
    let options = vec![
        ("Automatic".to_owned(), automatic),
        ("Use Map".to_owned(), Act::Pick(PointFor::Location)),
        (
            "Use Identifier".to_owned(),
            Act::All(vec![
                Act::Close,
                Act::Enter(Entry::Point(PointFor::Location)),
            ]),
        ),
    ];
    Popup::Choices(Box::new(Choices {
        title: "New Location".to_owned(),
        options,
        chosen: None,
    }))
}

/// The page's menu.
pub(super) fn menu(view: &View<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(fix) = view.suite.sensed.gps {
        rows.push(Row::Button(
            "Mark Waypoint".to_owned(),
            Act::Instead(mark(view, fix)),
        ));
    }
    if view.suite.receiver.searches() {
        rows.push(Row::Button(
            "New Location".to_owned(),
            Act::Instead(new_location()),
        ));
    }
    let chosen = LANDMARKS
        .iter()
        .position(|(_, kind)| *kind == view.state.landmark);
    let options = LANDMARKS.map(|(name, kind)| {
        let act = Act::All(vec![Act::Landmark(kind), Act::Close]);
        (name.to_owned(), act)
    });
    let types = Popup::Choices(Box::new(Choices {
        title: "Nearest Type".to_owned(),
        options: options.to_vec(),
        chosen,
    }));
    rows.push(Row::Button(
        "Change Nearest Type".to_owned(),
        Act::Instead(types),
    ));
    let reset = Command::Timer(TimerCommand::ResetFlight);
    rows.push(Row::Button(
        "Reset Flight Timer".to_owned(),
        Act::SendClose(reset),
    ));
    rows
}
