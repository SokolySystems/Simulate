//! Finding a waypoint by touching the map.

use sim_glass::{MapProjection, Rect, Theme, Ui};

use sim3x_avionics::command::Command;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::Suite;
use sim3x_avionics::suite::fms::{PlanCommand, UserCommand};
use sim3x_avionics::suite::proximity::ProximityCommand;
use sim3x_avionics::suite::receiver::GpsCommand;

use super::super::View;
use super::super::act::{Act, Page, PointFor, Popup, Tabs, Tool};
use super::super::forms::{self, Tile};
use super::super::popup::new_user_point;
use super::super::state::State;
use super::super::style::bold;
use super::features;

/// Where the map opens for a receiver that knows no place at all: the middle of the
/// country the databases cover.
const NOWHERE: LatLon = LatLon::new(39.8, -98.6);

/// The tab of the stored waypoints that lists the proximity circles.
const PROXIMITY_TAB: usize = 1;

impl State {
    /// Turns to the map with the pointer up, to look for a waypoint.
    pub(crate) fn pick(&mut self, what: PointFor, suite: &Suite) {
        self.show(Page::Map);
        let here = suite.sensed.gps.map(|fix| fix.at);
        let centre = here.or(suite.receiver.last_at).unwrap_or(NOWHERE);
        self.map.centre = Some(centre);
        self.map.cursor = Some(centre);
        self.map.feature = 0;
        self.picking = Some(what);
    }

    /// Goes back to where a waypoint was looked for from.
    pub(crate) fn picked(&mut self, what: PointFor) {
        self.picking = None;
        self.map.act(super::super::act::MapAct::Recentre);
        self.popups.clear();
        self.fresh_popup();
        if what == PointFor::Location {
            self.show(Page::Info);
        } else {
            self.tabs.insert(Tabs::UserPoints, PROXIMITY_TAB);
            self.open(Popup::Tool(Tool::UserPoints));
        }
    }
}

/// What taking `point` asks of the avionics.
pub(crate) fn picked(what: PointFor, point: NavPoint, suite: &Suite) -> Vec<Command> {
    if what == PointFor::Location {
        return vec![Command::Gps(GpsCommand::Location(point.at))];
    }
    let mut asked = Vec::new();
    let known = suite.fms.user_points.iter();
    let new = point.kind == PointKind::User && !known.clone().any(|p| p.ident == point.ident);
    if new {
        let store = PlanCommand::User(UserCommand::Store(Box::new(point.clone())));
        asked.push(Command::Plan(store));
    }
    let add = ProximityCommand::Add(Box::new(point));
    asked.push(Command::Proximity(add));
    asked
}

/// The strip beneath the map while a waypoint is looked for on it: what the pointer is on
/// is taken, or a new waypoint where there is nothing.
pub(super) fn strip(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, map: &MapProjection) {
    let (Some(what), Some(at)) = (view.state.picking, view.state.map.cursor) else {
        return;
    };
    let point = features::waypoints_at(view, map, at).into_iter().next();
    let point = point.unwrap_or_else(|| new_user_point(&view.suite.fms, at, view.db));
    let (_, foot) = map.rect.split_bottom(96.0);
    ui.canvas.fill(foot, Theme::WINDOW);
    ui.hit(foot, Act::Nothing);
    let (words, buttons) = foot.inset(6.0).split_top(28.0);
    let text = format!("Touch the map to move the pointer:  {}", point.ident);
    ui.lines(words, &text, bold(12.0, Theme::WHITE));
    let tiles = vec![
        Tile::new("Cancel", Act::PickNothing),
        Tile::new("Enter", Act::Take(what, Box::new(point))),
    ];
    let buttons = Rect::new(buttons.x, buttons.y + 4.0, buttons.w, 48.0);
    forms::grid(ui, buttons, 2, 48.0, tiles);
}
