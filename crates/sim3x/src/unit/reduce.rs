//! Does what was pressed.

use sim3x_avionics::Suite;
use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::navdata::{NavDb, NavPoint};
use sim3x_avionics::suite::fms::PlanCommand;

use super::DisplayUnit;
use super::act::{Act, Entry, KeyCap, MapAct, Pad, Page, PointFor, Popup, Tabs};

impl DisplayUnit {
    /// Does `act`, adding what it asks of the avionics to `out`.
    pub(super) fn act(&mut self, act: Act, suite: &Suite, db: &dyn NavDb, out: &mut Vec<Command>) {
        let state = &mut self.state;
        match act {
            Act::Nothing | Act::Scroll(..) | Act::Slide(_) => {}
            Act::Send(command) => out.push(command),
            Act::SendClose(command) => {
                out.push(command);
                state.close();
            }
            Act::All(acts) => {
                for act in acts {
                    self.act(act, suite, db, out);
                }
            }
            Act::ToggleSplit => state.toggle_split(),
            Act::Show(page) => state.show(page),
            Act::Open(Popup::Audio) => state.turn_over(Popup::Audio),
            Act::Open(popup) => {
                let messages = popup == Popup::Messages;
                state.open(popup);
                if messages {
                    out.push(Command::Alert(
                        sim3x_avionics::command::AlertCommand::SeeMessages,
                    ));
                }
            }
            Act::Instead(popup) => {
                state.popups.pop();
                state.open(popup);
            }
            Act::Enter(entry @ (Entry::Code | Entry::Frequency(_))) => {
                state.turn_over(Popup::Pad(Pad::new(entry, suite)));
            }
            Act::Enter(entry) => state.open(Popup::Pad(Pad::new(entry, suite))),
            Act::Close => state.close(),
            Act::CloseAll => {
                state.popups.clear();
                state.fresh_popup();
            }
            Act::Key(key) => self.key_cap(key, suite, db, out),
            Act::Map(map) => state.map.act(map),
            Act::Tab(tabs, index) => {
                state.tabs.insert(tabs, index);
                state.focus = None;
                // The column the products of the weather are chosen in stays where it is.
                if !matches!(tabs, Tabs::Weather | Tabs::Sky(_)) {
                    state.scrolls.clear();
                }
            }
            Act::Take(what, point) => self.take(what, *point, suite, out),
            Act::Pick(what) => state.pick(what, suite),
            Act::PickNothing => {
                state.picking = None;
                state.map.act(MapAct::Recentre);
            }
            Act::Landmark(kind) => state.landmark = kind,
            Act::Field(field) => self.put_field(field, suite, out),
            Act::ZoomInset(inset, steps) => {
                let last = super::state::RANGES_NM.len() as i32 - 1;
                if let Some(range) = state.inset_range.get_mut(inset) {
                    *range = (*range as i32 - steps).clamp(0, last) as usize;
                }
            }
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
                state.popups.clear();
                state.fresh_popup();
                out.push(Command::Plan(PlanCommand::Insert(index, Box::new(point))));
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
