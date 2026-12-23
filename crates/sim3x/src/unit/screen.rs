//! Puts the parts of the screen together.

use sim_glass::{
    ButtonLook, GlassError, Knob, LayerId, MapContent, MapView, Rect, Theme, Ui, UnitFrame, pt,
};

use sim3x_avionics::Suite;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::suite::nav::NavSource;
use sim3x_avionics::suite::settings::{KnobAction, Side};

use super::act::{Act, Entry, Popup};
use super::input::KnobJob;
use super::painter::{Painter, SCREEN};
use super::state::instruments_left;
use super::style::{bold, plain};
use super::{DisplayUnit, View, data_bar, eis, inset, level, notice, page, pfd, popup};

/// Where the parts stand.
pub(super) struct Panes {
    pub(super) engine: Rect,
    instruments: Rect,
    pub(super) page: Option<Rect>,
}

pub(super) fn panes(suite: &Suite, split: bool) -> Panes {
    let (_, rest) = SCREEN.split_top(data_bar::HEIGHT);
    let (middle, _) = rest.split_bottom(data_bar::STATUS_H);
    let (engine, rest) = if suite.settings.display.engine_side == Side::Left {
        middle.split_left(eis::WIDTH)
    } else {
        let (rest, engine) = middle.split_left(middle.w - eis::WIDTH);
        (engine, rest)
    };
    if !split {
        return Panes {
            engine,
            instruments: rest,
            page: None,
        };
    }
    let (left, right) = rest.split_left(rest.w / 2.0);
    let (instruments, page) = if instruments_left(suite) {
        (left, right)
    } else {
        (right, left)
    };
    Panes {
        engine,
        instruments,
        page: Some(page),
    }
}

/// Whether the pilot sets the course: a receiver's always, the flight plan's only while its
/// sequence is suspended to fly one.
const fn course_is_set(suite: &Suite) -> bool {
    match suite.nav.source {
        NavSource::Vloc(_) => true,
        NavSource::Gps => suite.fms.obs_deg.is_some(),
    }
}

/// What the rings of `knob` do, inner and then outer.
fn hint(unit: &DisplayUnit, knob: Knob, suite: &Suite, now_s: f64) -> [&'static str; 2] {
    let job = unit.job(knob, suite, now_s);
    if let Some(words) = level::hint(job) {
        return words;
    }
    match job {
        KnobJob::Volume(_) | KnobJob::Com(_) | KnobJob::Intercom => ["", ""],
        KnobJob::Main | KnobJob::Other(KnobAction::HeadingAltitude) => ["Heading", "Altitude"],
        KnobJob::Other(KnobAction::CourseBaro) if course_is_set(suite) => ["Course", "Baro"],
        KnobJob::Other(KnobAction::DirectorBaro) if suite.afcs.director => ["FD Bug", "Baro"],
        KnobJob::Other(_) => ["", "Baro"],
        KnobJob::Page => match unit.state.popups.last() {
            Some(Popup::Pad(pad)) if matches!(pad.entry, Entry::Frequency(_)) => ["kHz", "MHz"],
            Some(Popup::Pad(_)) => ["Enter", "Cursor"],
            Some(_) => ["Scroll", "Scroll"],
            None if unit.maps() => ["Zoom Map", "Select Page"],
            None => ["Scroll", "Select Page"],
        },
    }
}

/// Draws a frame and remembers what pressing each part of it does.
pub(super) fn draw(
    unit: &mut DisplayUnit,
    suite: &Suite,
    db: &dyn NavDb,
    now_s: f64,
) -> Result<UnitFrame, GlassError> {
    unit.state.follow(suite, now_s);
    unit.state.volumes.follow(suite, now_s);
    unit.cache.refresh(suite, db, &unit.state, now_s);
    let hints = [Knob::Left, Knob::Right].map(|knob| hint(unit, knob, suite, now_s));
    let view = View {
        suite,
        db,
        state: &unit.state,
        cache: &unit.cache,
        now_s,
    };
    let mut p = Painter::new(&mut unit.buffers, unit.touch.pressing());
    let sensed = &suite.sensed;
    p.frame.brightness = suite
        .settings
        .display
        .brightness(sensed.light_bus, sensed.cockpit_lux);
    let (projection, top_from) = if view.state.starting {
        startup(&mut p, &view)?;
        (None, 0)
    } else {
        compose(&mut p, &view, hints)?
    };
    let Painter { hits, frame, .. } = p;
    unit.hits = hits;
    unit.top_from = top_from;
    unit.projection = projection;
    let frame = focus(unit, frame)?;
    notice::draw(unit, frame, now_s)
}

type Composed = (Option<sim_glass::MapProjection>, usize);

/// The whole screen in use. Returns the map that can be dragged and where the regions of
/// what is on top begin.
fn compose(
    p: &mut Painter<'_>,
    view: &View<'_>,
    hints: [[&str; 2]; 2],
) -> Result<Composed, GlassError> {
    let suite = view.suite;
    let panes = panes(suite, view.state.split);
    let at = pfd::Layout::new(panes.instruments);
    instruments(p, view, &at)?;
    p.next_sheet();
    if at.wide && !pfd::unusual(suite) {
        inset::draw(p, view, &at)?;
    }
    let (bar, _) = SCREEN.split_top(data_bar::HEIGHT);
    let (_, foot) = SCREEN.split_bottom(data_bar::STATUS_H);
    let station = |khz: u32| view.cache.stations.get(&khz).cloned();
    let look = data_bar::BarLook {
        split: view.state.split,
        station: &station,
        volumes: view.state.volumes,
    };
    let [left, right] = hints;
    let hints = data_bar::Hints {
        left,
        right,
        now_s: view.now_s,
    };
    p.scene(|ui| {
        eis::draw(ui, view, panes.engine);
        data_bar::draw(ui, suite, bar, look);
        data_bar::status(ui, suite, foot, hints);
    })?;
    let mut top_from = p.hits.len();
    let mut projection = None;
    let mut windows = view.state.popups.as_slice();
    if let Some(area) = panes.page {
        // A window with a map of its own stands in the page's place: the scenes of a page
        // or a window beneath would lie over that map.
        if let Some(over) = popup::draw_flight_map(p, view, area)? {
            windows = over;
        } else {
            projection = page::draw(p, view, area)?;
        }
        let edge = if instruments_left(suite) {
            area.x
        } else {
            area.right()
        };
        p.scene(|ui| {
            let ends = [pt(edge, area.y), pt(edge, area.bottom())];
            ui.canvas.path(&ends, 2.0, Theme::EDGE);
        })?;
    }
    let page = panes.page.map(|area| area.split_bottom(page::BAR_H).0);
    page::warn(p, view, page.unwrap_or(panes.instruments))?;
    if level::has_shortcut(view) {
        p.scene(|ui| level::shortcut(ui, view))?;
    }
    for open in windows {
        top_from = p.hits.len();
        p.scene(|ui| popup::draw(ui, view, open))?;
    }
    Ok((projection, top_from))
}

fn instruments(p: &mut Painter<'_>, view: &View<'_>, at: &pfd::Layout) -> Result<(), GlassError> {
    let ahead = pfd::terrain_ahead(view.suite, at).filter(|_| view.state.terrain);
    let scene = pfd::Scene {
        suite: view.suite,
        db: view.db,
        cache: view.cache,
        at: *at,
        now_s: view.now_s,
        terrain_drawn: ahead.is_some(),
        g_away: view.state.g_away,
        traffic_since_s: view.state.traffic_since_s,
    };
    if let Some(ahead) = ahead {
        p.map(MapView {
            id: pfd::TERRAIN_AHEAD.to_owned(),
            rect: at.area,
            content: MapContent::Conformal(ahead),
        });
    }
    p.scene(|ui| ui.clip(at.area, |ui| pfd::draw_behind(ui, &scene)))?;
    p.scene(|ui| ui.clip(at.area, |ui| pfd::draw_upper(ui, &scene)))?;
    p.scene(|ui| ui.clip(at.area, |ui| pfd::draw_lower(ui, &scene)))
}

/// The page power comes on with: the databases aboard, to be read before flight.
fn startup(p: &mut Painter<'_>, view: &View<'_>) -> Result<(), GlassError> {
    p.scene(|ui| {
        ui.canvas.fill(SCREEN, Theme::BLACK);
        let middle = SCREEN.centre().x;
        ui.canvas
            .text(pt(middle, 70.0), bold(34.0, Theme::WHITE), "SIM3X");
        let tail = format!(
            "{}  {}",
            view.suite.aircraft.type_name, view.suite.aircraft.registration
        );
        ui.canvas
            .text(pt(middle, 116.0), plain(14.0, Theme::LABEL), &tail);
        let words = "For simulation only. Not for navigation.";
        ui.canvas
            .text(pt(middle, 146.0), bold(14.0, Theme::YELLOW), words);
        let window = Rect::centred(pt(middle, 410.0), 780.0, 480.0);
        let inside = ui.window(window, "Databases", None);
        popup::databases(ui, view, inside);
        let button = Rect::centred(pt(middle, 706.0), 260.0, 72.0);
        let look = ButtonLook::default().sized(18.0);
        ui.button(button, "Continue", look, Act::Continue);
    })
}

/// Marks what the knob is on.
fn focus(unit: &mut DisplayUnit, frame: UnitFrame) -> Result<UnitFrame, GlassError> {
    let count = unit.focusable().count();
    if unit.state.focus.is_some_and(|at| at >= count) {
        unit.state.focus = None;
    }
    let at = unit.state.focus;
    let Some(rect) = at.and_then(|at| unit.focusable().nth(at).map(|hit| hit.rect)) else {
        return Ok(frame);
    };
    let mut p = Painter::over(&mut unit.buffers, frame);
    p.scene(|ui: &mut Ui<'_, '_, Act>| {
        ui.canvas.layer(LayerId::Annunciation);
        ui.canvas.frame(rect.inset(-1.0), 3.0, Theme::CYAN);
    })?;
    Ok(p.frame)
}
