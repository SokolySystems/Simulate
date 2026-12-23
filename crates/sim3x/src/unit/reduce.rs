//! Does what was pressed.

use sim3x_avionics::Suite;
use sim3x_avionics::command::{AlertCommand, Command, Setting};
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit, UserCommand};

use super::act::{Act, Entry, KeyCap, MapAct, Pad, Page, PointFor, Popup, Tabs};
use super::page::pointed;
use super::{DisplayUnit, View};

impl DisplayUnit {
    /// Does `act`, adding what it asks of the avionics to `out`.
    pub(super) fn act(&mut self, act: Act, suite: &Suite, db: &dyn NavDb, out: &mut Vec<Command>) {
        let state = &mut self.state;
        match act {
            Act::Nothing | Act::Scroll(..) | Act::Slide(_) => {}
            Act::Send(command) => {
                self.follow_user(&command);
                out.push(command);
            }
            Act::SendClose(command) => {
                self.follow_user(&command);
                out.push(command);
                let state = &mut self.state;
                state.close();
            }
            Act::Edit(edit) => out.push(state.worked_on().edit(edit)),
            Act::All(acts) => {
                for act in acts {
                    self.act(act, suite, db, out);
                }
            }
            Act::ToggleSplit => state.toggle_split(),
            Act::Show(page) => state.show(page),
            Act::Open(Popup::Audio) => state.turn_over(Popup::Audio),
            Act::Open(popup) => {
                if popup == Popup::Messages {
                    out.push(Command::Alert(AlertCommand::SeeMessages));
                }
                state.open(popup);
            }
            Act::Instead(popup) => {
                state.popups.pop();
                state.open(popup);
            }
            Act::Enter(entry) => {
                let over = matches!(entry, Entry::Code | Entry::Frequency(_));
                let pad = Popup::Pad(Pad::new(entry, suite, state.worked_on()));
                if over {
                    state.turn_over(pad);
                } else {
                    state.open(pad);
                }
            }
            Act::Close => state.close(),
            Act::CloseAll => state.back_to_plan(),
            Act::Key(key) => self.key_cap(key, suite, db, out),
            Act::Map(map) => state.map.act(map),
            Act::Draft(act) => self.draft(act, suite, db, out),
            Act::Tab(tabs, index) => {
                state.tabs.insert(tabs, index);
                state.focus = None;
                // The column the products of the weather are chosen in stays where it is.
                if !matches!(tabs, Tabs::Weather | Tabs::Sky(_)) {
                    state.scrolls.clear();
                }
            }
            Act::DirectTo => self.direct_to(suite, db),
            Act::Take(what, point) => self.take(what, *point, suite, out),
            Act::Pick(what) => state.pick(what, suite),
            Act::PickNothing => {
                state.picking = None;
                state.map.act(MapAct::Recentre);
            }
            Act::Landmark(kind) => state.landmark = kind,
            Act::Field(field) => self.put_field(field, suite, out),
            Act::ZoomInset(inset, steps) => state.zoom_inset(inset, steps),
            Act::Hazard(act) => state.hazards.act(act),
            Act::PutGAway => state.g_away = true,
            Act::Fill(value) => {
                if let Some(Popup::Pad(pad)) = state.popups.last_mut() {
                    pad.typed = value;
                    pad.fresh = true;
                }
            }
            Act::Continue => state.begin(&suite.settings.display),
        }
    }

    fn key_cap(&mut self, key: KeyCap, suite: &Suite, db: &dyn NavDb, out: &mut Vec<Command>) {
        let Some(Popup::Pad(pad)) = self.state.popups.last_mut() else {
            return;
        };
        if !matches!(key, KeyCap::Enter | KeyCap::Transfer | KeyCap::EnterIdent) {
            pad.press(key);
            return;
        }
        match pad.enter(key, suite, db) {
            Ok(act) => self.act(act, suite, db, out),
            Err(why) => self.state.refused = Some(why),
        }
    }

    /// Uses a waypoint for what it was looked up for.
    fn take(&mut self, what: PointFor, point: NavPoint, suite: &Suite, out: &mut Vec<Command>) {
        let state = &mut self.state;
        match what {
            PointFor::Direct => {
                state.direct = Some(point);
                state.popups.clear();
                state.open(Popup::Direct);
            }
            PointFor::Insert(index) => {
                let edit = PlanEdit::Insert(index, Box::new(point));
                out.push(state.worked_on().edit(edit));
                state.back_to_plan();
            }
            PointFor::Tune(id) => state.open_airport(id, &point),
            PointFor::Proximity | PointFor::Location => {
                out.extend(super::page::picked(what, point, suite));
                state.picked(what);
            }
            PointFor::Look => {
                state.looked_up = Some(point);
                state.map.act(MapAct::Recentre);
                state.show(Page::Waypoint);
            }
            PointFor::Procedures(kind) => {
                let list = |popup: &Popup| matches!(popup, Popup::Procedures { .. });
                let beneath = state.popups.iter().rposition(list);
                state.popups.truncate(beneath.unwrap_or(0));
                let airport = point.ident;
                state.open(Popup::Procedures { airport, kind });
            }
        }
    }

    /// Opens the direct-to window on the waypoint of the page, or on what the map's pointer
    /// is on. With neither it offers the active waypoint.
    pub(super) fn direct_to(&mut self, suite: &Suite, db: &dyn NavDb) {
        let view = View {
            suite,
            db,
            state: &self.state,
            cache: &self.cache,
            now_s: 0.0,
        };
        let point = match self.state.page {
            _ if !self.state.split => None,
            Page::Waypoint => self.state.subject(suite).cloned(),
            _ => self.projection.and_then(|map| pointed(&view, &map)),
        };
        self.state.direct = point;
        self.state.popups.clear();
        self.state.open(Popup::Direct);
    }

    /// Keeps looking at a stored waypoint that is being changed, and no longer at one that
    /// is being deleted.
    fn follow_user(&mut self, command: &Command) {
        let Command::Plan(PlanCommand::User(command)) = command else {
            return;
        };
        let (ident, next) = match command {
            UserCommand::Change(ident, point) => (ident, Some(point.as_ref())),
            UserCommand::Delete(ident) => (ident, None),
            UserCommand::Store(_) => return,
        };
        let state = &mut self.state;
        for looked_at in [&mut state.looked_up, &mut state.direct] {
            let same = |point: &NavPoint| point.kind == PointKind::User && point.ident == *ident;
            if looked_at.as_ref().is_some_and(same) {
                *looked_at = next.cloned();
            }
        }
    }

    /// Puts a field where the open list of fields was opened for.
    fn put_field(
        &mut self,
        field: sim3x_avionics::suite::settings::DataField,
        suite: &Suite,
        out: &mut Vec<Command>,
    ) {
        match self.state.popups.last() {
            Some(Popup::BarField(index)) => {
                let mut bar = suite.settings.data_bar.clone();
                if let Some(place) = bar.fields.get_mut(*index) {
                    *place = field;
                }
                out.push(Command::Set(Setting::DataBar(bar)));
            }
            Some(Popup::InfoField(index)) => {
                let mut fields = suite.settings.info_fields.clone();
                if let Some(place) = fields.0.get_mut(*index) {
                    *place = field;
                }
                out.push(Command::Set(Setting::Info(fields)));
            }
            _ => return,
        }
        self.state.close();
    }
}
