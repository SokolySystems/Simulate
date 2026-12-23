//! The flight instruments.

mod afcs;
mod airspeed;
mod altitude;
mod attitude;
mod boxes;
mod director;
mod gmeter;
mod hsi;
mod needles;
mod pathways;
mod rounds;
mod slip;
mod vertical;

use sim_glass::{ConformalView, Point, Rect, Ui, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::FEET_PER_METRE;
use sim3x_avionics::suite::settings::GMeterView;

use super::act::Act;

pub(crate) use altitude::HPA_PER_INHG;

/// Pixels a degree of pitch takes.
const PX_PER_DEG: f32 = 14.6;
/// Name of the picture of the terrain ahead.
pub(crate) const TERRAIN_AHEAD: &str = "terrain-ahead";
/// Load above which the accelerometer shows itself, g.
const HIGH_G: f64 = 2.1;
/// Load below which it does.
const LOW_G: f64 = -0.5;

/// Where the instruments stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    /// The whole pane.
    pub(crate) area: Rect,
    /// The aircraft symbol.
    pub(crate) centre: Point,
    /// The airspeed tape.
    pub(crate) airspeed: Rect,
    /// The altitude tape.
    pub(crate) altitude: Rect,
    /// The vertical speed scale.
    pub(crate) vertical: Rect,
    /// The centre of the compass.
    pub(crate) compass: Point,
    /// Whether there is room beside the compass for windows.
    pub(crate) wide: bool,
}

impl Layout {
    /// The layout in `area`.
    pub(crate) fn new(area: Rect) -> Self {
        let wide = area.w > 800.0;
        let middle = area.centre().x;
        // A wider pane lets the tapes stand further from the attitude indicator.
        let spread = if wide { 27.0 } else { 0.0 };
        let centre = pt(middle, area.y + 199.0);
        let tape = |x: f32, w: f32| Rect::new(x, area.y + 60.0, w, 278.0);
        let altitude = tape(middle + 154.0 + spread, 96.0);
        Self {
            area,
            centre,
            airspeed: tape(middle - 272.0 - spread, 97.0),
            altitude,
            vertical: Rect::new(altitude.right(), centre.y - 128.0, 26.0, 256.0),
            compass: pt(middle, area.y + 539.0),
            wide,
        }
    }

    /// The two windows beside the compass.
    pub(crate) fn insets(&self) -> [Rect; 2] {
        let top = self.compass.y - 128.0;
        let height = self.area.bottom() - top - 6.0;
        [
            Rect::new(self.area.x + 8.0, top, 299.0, height),
            Rect::new(self.area.right() - 307.0, top, 299.0, height),
        ]
    }
}

/// What the flight instruments are drawn from.
#[derive(Clone, Copy)]
pub(crate) struct Scene<'a> {
    pub(crate) suite: &'a Suite,
    pub(crate) at: Layout,
    /// The display's clock, seconds.
    pub(crate) now_s: f64,
    /// The host draws the terrain ahead beneath the instruments.
    pub(crate) terrain_drawn: bool,
}

/// The accelerometer takes the compass's place.
fn shows_g(suite: &Suite) -> bool {
    match suite.settings.pfd.g_meter {
        GMeterView::Off => false,
        GMeterView::On => true,
        GMeterView::Auto => suite.sensed.attitude.is_some_and(|attitude| {
            !(LOW_G..=HIGH_G).contains(&attitude.normal_g)
                || attitude.roll_deg.abs() > 65.0
                || !(-20.0..=30.0).contains(&attitude.pitch_deg)
        }),
    }
}

/// Draws the attitude, the tapes and everything about them.
pub(crate) fn draw_upper(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    attitude::draw(ui, scene);
    if scene.suite.settings.pfd.round_gauges && scene.at.wide {
        rounds::draw(ui, scene);
    } else {
        airspeed::draw(ui, scene);
        altitude::draw(ui, scene);
        vertical::draw(ui, scene);
    }
    slip::draw(ui, scene);
    afcs::draw(ui, scene);
}

/// Draws the compass and the readouts round it.
pub(crate) fn draw_lower(ui: &mut Ui<'_, '_, Act>, scene: &Scene<'_>) {
    if shows_g(scene.suite) {
        gmeter::draw(ui, scene.suite, scene.at.compass, 120.0);
    } else {
        hsi::draw(ui, scene);
    }
    boxes::draw(ui, scene);
}

/// The accelerometer alone, for a window.
pub(crate) fn draw_g(ui: &mut Ui<'_, '_, Act>, suite: &Suite, centre: Point, radius: f32) {
    gmeter::draw(ui, suite, centre, radius);
}

/// The view of the terrain ahead the host is to draw beneath the instruments, when the
/// position and the attitude are known.
pub(crate) fn terrain_ahead(suite: &Suite, at: &Layout) -> Option<ConformalView> {
    let pfd = &suite.settings.pfd;
    if !pfd.synthetic_vision || (pfd.round_attitude && at.wide) {
        return None;
    }
    let (fix, attitude) = (suite.sensed.gps?, suite.sensed.attitude?);
    let heading = attitude.heading_deg?;
    Some(ConformalView {
        lat_deg: fix.at.lat_deg,
        lon_deg: fix.at.lon_deg,
        height_msl_m: fix.altitude_ft / FEET_PER_METRE,
        heading_true_deg: heading + suite.flight.variation_deg,
        pitch_deg: attitude.pitch_deg,
        bank_deg: attitude.roll_deg,
        pixels_per_degree: f64::from(PX_PER_DEG),
        boresight: [
            f64::from(at.centre.x - at.area.x),
            f64::from(at.centre.y - at.area.y),
        ],
    })
}
