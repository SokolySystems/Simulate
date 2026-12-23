//! How the displays themselves are set up.

use libm::log10f;
use serde::{Deserialize, Serialize};

/// Light in the cockpit from which on the photocell asks for all of the backlight, lux.
const BRIGHT_LUX: f32 = 3_000.0;

/// Which side of a display something is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Side {
    /// The left.
    #[default]
    Left,
    /// The right.
    Right,
}

/// How a day and a night palette are chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColourMode {
    /// Full colour.
    #[default]
    Day,
    /// High contrast.
    Night,
    /// By the time of day.
    Auto,
}

/// What the backlight follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BacklightControl {
    /// The pilot's own setting.
    #[default]
    Manual,
    /// The dimmer of the cockpit's lights.
    LightBus,
    /// The light that falls on the bezel.
    PhotoCell,
}

/// The page a display starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StartupPage {
    /// The display's own choice, the map.
    #[default]
    Auto,
    /// The map.
    Map,
    /// The charts.
    Charts,
    /// The active flight plan.
    Plan,
    /// The weather.
    Weather,
    /// The terrain.
    Terrain,
    /// The information page.
    Info,
}

/// The displays themselves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DisplaySetup {
    /// What the backlight follows.
    pub backlight_control: BacklightControl,
    /// The backlight the pilot has set, zero to one.
    pub backlight: f32,
    /// The side the flight instruments take when the screen is split.
    pub split_side: Side,
    /// The side the engine strip stands on.
    pub engine_side: Side,
    /// The flight display starts with its screen split.
    pub starts_split: bool,
    /// The page beside it.
    pub startup_page: StartupPage,
    /// Pressing `BACK` splits or joins the screen, as holding it always does.
    pub back_splits: bool,
    /// Zoom buttons are drawn on maps.
    pub zoom_buttons: bool,
    /// Turning the knob clockwise zooms out.
    pub zoom_reversed: bool,
    /// The map's palette.
    pub map_colours: ColourMode,
    /// The charts' palette.
    pub chart_colours: ColourMode,
    /// Holding `MENU` saves a picture of the screen.
    pub screenshots: bool,
    /// The checklists are among the main pages.
    pub checklist_page: bool,
    /// The keyboard is laid out in alphabetical order instead of a typewriter's.
    pub alphabetical_keys: bool,
}

impl Default for DisplaySetup {
    fn default() -> Self {
        Self {
            backlight_control: BacklightControl::Manual,
            backlight: 1.0,
            split_side: Side::Left,
            engine_side: Side::Left,
            starts_split: true,
            startup_page: StartupPage::Auto,
            back_splits: false,
            zoom_buttons: true,
            zoom_reversed: false,
            map_colours: ColourMode::Day,
            chart_colours: ColourMode::Day,
            screenshots: true,
            checklist_page: true,
            alphabetical_keys: true,
        }
    }
}

impl DisplaySetup {
    /// The least backlight, by which the display can still be read in the dark.
    pub const DIMMEST: f32 = 0.05;

    /// The backlight to give now, zero to one, with `light_bus` the cockpit's dimmer and
    /// `cockpit_lux` the light on the bezel. What is not there leaves it to the pilot's
    /// own setting.
    #[must_use]
    pub fn brightness(&self, light_bus: Option<f32>, cockpit_lux: Option<f32>) -> f32 {
        let followed = match self.backlight_control {
            BacklightControl::Manual => None,
            BacklightControl::LightBus => light_bus,
            // The eye judges light by its ratio.
            BacklightControl::PhotoCell => {
                cockpit_lux.map(|lux| log10f(lux.max(1.0)) / log10f(BRIGHT_LUX))
            }
        };
        followed.unwrap_or(self.backlight).clamp(Self::DIMMEST, 1.0)
    }
}
