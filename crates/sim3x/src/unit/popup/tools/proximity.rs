//! The waypoints with a circle around them that the pilot is warned of entering.

use sim_glass::{ButtonLook, Rect, Ui};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::proximity::ProximityCommand;

use super::super::super::View;
use super::super::super::act::{Act, Choices, Entry, ListId, NumberFor, PointFor, Popup};
use super::super::super::forms::{self, Row};
use super::super::find;

/// The list: each waypoint with the radius of its circle.
pub(crate) fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let points = &view.suite.proximity.points;
    if points.is_empty() {
        forms::nothing(ui, area, "No Proximity Waypoints");
        return;
    }
    let place = (ListId::Popup, area, 56.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        let Some(kept) = points.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        let (left, right) = cell.split_left(cell.w - 104.0);
        let row = Rect::new(left.x, left.y, left.w - 4.0, left.h);
        find::row(ui, view, row, &kept.point);
        let look = Act::Take(PointFor::Look, Box::new(kept.point.clone()));
        let remove = Act::Send(Command::Proximity(ProximityCommand::Remove(index)));
        let question = format!("Delete the circle around {}?", kept.point.ident);
        let options = vec![
            ("Show".to_owned(), look),
            (
                "Delete".to_owned(),
                Act::Instead(Popup::asking(question, remove)),
            ),
        ];
        ui.hit(
            row,
            super::super::options::chooser(&kept.point.ident, options),
        );
        let radius = format!("{:.1} NM", kept.radius_nm);
        let entry = Entry::Number(NumberFor::ProximityRadius(index));
        let look = ButtonLook::default().sized(11.0);
        ui.setting(right, "Radius", &radius, look, Act::Enter(entry));
    });
}

/// The menu of the list.
pub(crate) fn menu(view: &View<'_>) -> Vec<Row> {
    let alarms = view.suite.settings.alarms;
    let choices = Choices {
        title: "New Proximity Waypoint".to_owned(),
        options: vec![
            ("Use Map".to_owned(), Act::Pick(PointFor::Proximity)),
            (
                "Use Identifier".to_owned(),
                Act::All(vec![
                    Act::Close,
                    Act::Enter(Entry::Point(PointFor::Proximity)),
                ]),
            ),
        ],
        chosen: None,
    };
    let toggled = if alarms.proximity {
        "Disable Proximity Alarms"
    } else {
        "Enable Proximity Alarms"
    };
    let mut set = alarms;
    set.proximity = !alarms.proximity;
    vec![
        Row::Button(
            "New Proximity Waypoint".to_owned(),
            Act::Instead(Popup::Choices(Box::new(choices))),
        ),
        Row::Button(
            toggled.to_owned(),
            Act::SendClose(Command::Set(Setting::Alarms(set))),
        ),
    ]
}
