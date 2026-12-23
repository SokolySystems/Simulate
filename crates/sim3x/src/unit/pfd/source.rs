//! What the course needle follows: its source, its scale, its course, and what stands out
//! of the ordinary.

use sim_glass::{Align, GroupId, LayerId, Rect, Rgba8, Theme, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::suite::fms::PlanSource;
use sim3x_avionics::suite::nav::{NavSource, SourceKind};

use super::super::act::{Act, Entry, Popup};
use super::super::style::flight;
use super::Scene;

/// Colour of the needle of `suite`'s source, and of all that belongs to it.
pub(super) fn colour(suite: &Suite) -> Rgba8 {
    if suite.nav.source == NavSource::Gps {
        Theme::MAGENTA
    } else {
        Theme::GREEN
    }
}

/// The course beside the compass: the pilot's own while one is held or a receiver is
/// followed, that of the leg while there is guidance along it.
pub(super) fn course_deg(suite: &Suite) -> Option<f64> {
    match suite.nav.source {
        NavSource::Gps => suite.fms.obs_deg.or(suite.nav.cdi.course()),
        NavSource::Vloc(_) => Some(suite.nav.cdi.course_deg),
    }
}

/// What the course is called, and what touching it does.
pub(super) fn course_button(suite: &Suite) -> (&'static str, Act) {
    if suite.nav.source != NavSource::Gps {
        return ("CRS", Act::Enter(Entry::Course));
    }
    if suite.fms.obs_deg.is_some() {
        return ("OBS", Act::Enter(Entry::Obs));
    }
    if suite.fms.leg.is_none() {
        return ("CRS", Act::Nothing);
    }
    // Holding a course ends the sequence of the plan, so the pilot is asked first.
    let ask = Popup::Confirm {
        question: "Set OBS and hold?".to_owned(),
        act: Box::new(Act::Enter(Entry::Obs)),
    };
    ("CRS", Act::Open(ask))
}

/// The words in the four quarters of the compass.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let suite = scene.suite;
    let centre = scene.at.compass;
    let name = match (suite.nav.source, suite.nav.cdi.kind) {
        (NavSource::Gps, _) => "GPS".to_owned(),
        (NavSource::Vloc(n), SourceKind::Localizer) => format!("LOC{}", n + 1),
        (NavSource::Vloc(n), _) => format!("VOR{}", n + 1),
    };
    let own = colour(suite);
    ui.canvas.layer(LayerId::Guidance);
    let (left, right) = (centre.x - 40.0, centre.x + 40.0);
    let (above, beneath, below) = (centre.y - 38.0, centre.y - 16.0, centre.y + 20.0);
    word(ui, left, above, &name, own);
    if suite.nav.source != NavSource::Gps {
        return;
    }
    let internal = suite.fms.source == PlanSource::Internal;
    // A lost position is told in the place that otherwise says whose plan is flown.
    if suite.sensed.gps.is_none() {
        word(ui, left, beneath, "LOI", Theme::YELLOW);
    } else if internal {
        word(ui, left, beneath, "INT", Theme::CYAN);
    }
    if suite.fms.suspended {
        word(ui, right, below, "SUSP", Theme::YELLOW);
    } else if suite.fms.obs_deg.is_some() {
        word(ui, right, below, "OBS", Theme::YELLOW);
    }
    let scale = suite.fms.guidance.map(|guidance| guidance.full_scale_nm);
    match (internal, scale) {
        (true, Some(scale)) => {
            word(ui, right, above, &format!("{scale:.2}NM"), own);
            word(ui, right, beneath, "VFR", own);
        }
        (true, None) => word(ui, right, above, "VFR", own),
        (false, _) => {
            if scale.is_some() {
                word(ui, right, above, suite.fms.phase_name(), own);
            }
        }
    }
    across(ui, scene);
}

/// How far off the course the aircraft is, once the needle can no longer show it.
fn across(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    let cdi = &scene.suite.nav.cdi;
    let off_scale = cdi.right.is_some_and(|right| right.abs() > 1.0);
    let Some(across) = cdi.across_nm.filter(|_| off_scale) else {
        return;
    };
    let at = pt(scene.at.compass.x, scene.at.compass.y + 44.0);
    let text = format!("{:.2}", across.abs());
    let small = flight(8.5, Theme::MAGENTA);
    let value = flight(11.0, Theme::MAGENTA).of(GroupId::Nav);
    ground(ui, at.x, at.y, 100.0);
    let runs = [(small, "XTK "), (value, text.as_str()), (small, " NM")];
    ui.canvas.runs(at, Align::Centre, &runs);
}

/// A word with a dark ground, so that the needle and the dots do not run through it.
pub(super) fn word(ui: &mut Ui<'_, '_, Act>, x: f32, y: f32, text: &str, colour: Rgba8) {
    let style = flight(10.5, colour);
    let wide = ui.canvas.width(style, text);
    ground(ui, x, y, wide + 6.0);
    ui.canvas.text(pt(x, y), style, text);
}

fn ground(ui: &mut Ui<'_, '_, Act>, x: f32, y: f32, wide: f32) {
    let dark = Rgba8::rgba(12, 14, 16, 232);
    let plate = Rect::centred(pt(x, y), wide, 16.0);
    ui.canvas.rounded(plate, 3.0, Some(dark), None);
}
