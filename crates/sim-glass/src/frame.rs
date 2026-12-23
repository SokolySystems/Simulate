//! What a display unit shows in one frame: scenes, and the maps beneath them.

use serde::{Deserialize, Serialize};

use crate::{MapProjection, Rect};

/// One encoded Indicate scene and where on the screen it goes. A scene is drawn in its
/// rectangle's own pixels with the origin at the top-left corner, and clipped to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneSlot {
    /// Where on the screen.
    pub rect: Rect,
    /// The encoded scene.
    pub scene: Vec<u8>,
}

/// Which parts of the ground a top-down map shows beneath a panel's own symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MapDetail {
    /// Terrain coloured by height.
    pub topography: bool,
    /// White ground, as on a chart for flight by instruments.
    pub white: bool,
    /// Rivers, lakes and the sea.
    pub water: bool,
    /// Roads and railways.
    pub roads: bool,
    /// Towns and their names.
    pub places: bool,
    /// State and national borders.
    pub borders: bool,
    /// Taxiways, aprons and buildings of an airport.
    pub airport_surface: bool,
    /// Drawn for the night: darker ground with brighter marks on it.
    pub night: bool,
}

impl Default for MapDetail {
    fn default() -> Self {
        Self {
            topography: true,
            white: false,
            water: true,
            roads: true,
            places: true,
            borders: true,
            airport_surface: true,
            night: false,
        }
    }
}

/// A map seen from straight above.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TopDownView {
    /// Where the map looks and how large it draws.
    pub projection: MapProjection,
    /// What it shows.
    pub detail: MapDetail,
}

/// A published aeronautical chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Chart {
    /// For flight by visual rules: sectional charts.
    Visual,
    /// For instrument flight along the low airways.
    LowEnroute,
    /// For instrument flight along the high airways.
    HighEnroute,
}

/// A published chart seen from straight above.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChartView {
    /// Where the chart is looked at and how large it is drawn.
    pub projection: MapProjection,
    /// Which chart.
    pub chart: Chart,
    /// The chart is drawn light on dark, for the night.
    pub night: bool,
}

/// Terrain seen through the windscreen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConformalView {
    /// Latitude of the eye, degrees.
    pub lat_deg: f64,
    /// Longitude of the eye, degrees.
    pub lon_deg: f64,
    /// Height of the eye above mean sea level, metres.
    pub height_msl_m: f64,
    /// True heading, degrees.
    pub heading_true_deg: f64,
    /// Pitch, degrees nose up.
    pub pitch_deg: f64,
    /// Bank, degrees right wing down.
    pub bank_deg: f64,
    /// Screen pixels per degree at the aircraft symbol, vertically and across.
    pub pixels_per_degree: f64,
    /// The aircraft symbol, in the view's own pixels from its top-left corner: where the
    /// nose points.
    pub boresight: [f64; 2],
}

/// What a map view looks at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MapContent {
    /// From straight above.
    TopDown(TopDownView),
    /// Through the windscreen.
    Conformal(ConformalView),
    /// A published chart from straight above.
    Chart(ChartView),
}

/// A map a host's map engine draws beneath a unit's scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapView {
    /// The view's name, the same from frame to frame, so an engine keeps its surface.
    pub id: String,
    /// Where on the screen.
    pub rect: Rect,
    /// What it looks at.
    pub content: MapContent,
}

/// Maps, and scenes over all of them in order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// The maps.
    pub maps: Vec<MapView>,
    /// The scenes.
    pub scenes: Vec<SceneSlot>,
}

/// How many sheets a frame has: one for a screenful of instruments, and one for the
/// windows over it, whose maps cover what lies beneath them.
pub const SHEETS: usize = 2;

/// What a display unit shows in one frame. Each sheet lies over the one before it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitFrame {
    /// Width and height of the screen, pixels.
    pub size: [u32; 2],
    /// Backlight, 0 off to 1 full.
    pub brightness: f32,
    /// The sheets, the lowest first.
    pub sheets: [Sheet; SHEETS],
}

impl UnitFrame {
    /// Every map of the frame.
    pub fn maps(&self) -> impl Iterator<Item = &MapView> {
        self.sheets.iter().flat_map(|sheet| &sheet.maps)
    }
}
