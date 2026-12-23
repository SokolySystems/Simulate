//! What the pilot has set up, shared by every display of the suite.

use alloc::vec;
use alloc::vec::Vec;

mod fields;
mod hazards;
mod map;
mod shown;

pub use fields::{DataField, FlightField, FuelField, PlaceField, PlanField};
pub use hazards::{
    AltitudeMode, CautionElevation, HazardSetup, LookAhead, Sensitivity, TerrainSetup, TrafficSetup,
};
pub use map::{
    AirportFeatures, AirspaceFeatures, Airways, DetailLevel, MapLayers, MapOrientation, MapSetup,
    MapType, NavaidFeatures, TextSize,
};
pub use shown::{Shown, TrafficOnMap, WeatherOnMap};

use serde::{Deserialize, Serialize};

/// Units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Units {
    /// Air temperature is shown in Fahrenheit.
    pub fahrenheit: bool,
    /// The altimeter setting is shown in hectopascals.
    pub hectopascals: bool,
    /// Weights are shown in kilograms.
    pub kilograms: bool,
}

/// How the wind is shown on the flight display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WindView {
    /// Not at all.
    Off,
    /// An arrow with its direction and speed.
    #[default]
    SpeedAndDirection,
    /// Head wind and cross wind.
    Components,
}

/// When the accelerometer takes the compass's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GMeterView {
    /// Never.
    Off,
    /// At unusual loads and attitudes.
    #[default]
    Auto,
    /// Always.
    On,
}

/// What the second set of knobs does on the flight display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KnobAction {
    /// Course on the inner ring, altimeter setting on the outer.
    #[default]
    CourseBaro,
    /// The director's reference on the inner ring, altimeter setting on the outer.
    DirectorBaro,
    /// Heading on the inner ring, altitude on the outer.
    HeadingAltitude,
}

/// What an inset window beside the compass shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Inset {
    /// Nothing.
    #[default]
    Off,
    /// A map.
    Map,
    /// Traffic.
    Traffic,
    /// The flight plan.
    FlightPlan,
    /// The nearest airports.
    NearestAirports,
    /// The accelerometer.
    GMeter,
}

/// The flight display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PfdSetup {
    /// Airspeed, altitude and vertical speed are round gauges instead of tapes.
    pub round_gauges: bool,
    /// The attitude indicator is a round gauge instead of the whole screen.
    pub round_attitude: bool,
    /// The roll scale stays fixed and its pointer moves with the sky.
    pub sky_pointer: bool,
    /// The wind.
    pub wind: WindView,
    /// The accelerometer.
    pub g_meter: GMeterView,
    /// The second set of knobs.
    pub other_knob: KnobAction,
    /// Pressing an inner knob exchanges the two sets.
    pub press_toggles_knob: bool,
    /// The deviation scale under the slip indicator is shown.
    pub lateral_deviation: bool,
    /// The bank of a standard-rate turn is marked.
    pub standard_rate: bool,
    /// Terrain is drawn behind the attitude indicator.
    pub synthetic_vision: bool,
    /// The flight path marker is shown.
    pub flight_path_marker: bool,
    /// The plan is drawn as gates in the sky.
    pub pathways: bool,
    /// Traffic is drawn in the sky.
    pub traffic: bool,
    /// The director shows crossed bars instead of a chevron.
    pub dual_cue: bool,
    /// The inset windows left and right of the compass.
    pub insets: [Inset; 2],
}

impl Default for PfdSetup {
    fn default() -> Self {
        Self {
            round_gauges: false,
            round_attitude: false,
            sky_pointer: false,
            wind: WindView::default(),
            g_meter: GMeterView::default(),
            other_knob: KnobAction::default(),
            press_toggles_knob: false,
            lateral_deviation: true,
            standard_rate: true,
            synthetic_vision: true,
            flight_path_marker: true,
            pathways: true,
            traffic: true,
            dual_cue: false,
            insets: [Inset::Off; 2],
        }
    }
}

/// Which side of a display the flight instruments are on.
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

/// The displays themselves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DisplaySetup {
    /// Backlight, zero to one.
    pub backlight: f32,
    /// The backlight follows the light in the cockpit.
    pub photocell: bool,
    /// The side the flight instruments take when the screen is split.
    pub split_side: Side,
    /// The flight display starts with its screen split.
    pub starts_split: bool,
    /// Holding `BACK` splits or joins the screen; otherwise pressing it does.
    pub back_splits: bool,
    /// Zoom buttons are drawn on maps.
    pub zoom_buttons: bool,
    /// Turning the knob clockwise zooms out.
    pub zoom_reversed: bool,
    /// The map's palette.
    pub map_colours: ColourMode,
    /// The charts' palette.
    pub chart_colours: ColourMode,
    /// The checklists are among the main pages.
    pub checklist_page: bool,
    /// The keyboard is laid out in alphabetical order instead of a typewriter's.
    pub alphabetical_keys: bool,
}

impl Default for DisplaySetup {
    fn default() -> Self {
        Self {
            backlight: 1.0,
            photocell: false,
            split_side: Side::Left,
            starts_split: true,
            back_splits: true,
            zoom_buttons: true,
            zoom_reversed: false,
            map_colours: ColourMode::Day,
            chart_colours: ColourMode::Day,
            checklist_page: true,
            alphabetical_keys: true,
        }
    }
}

/// Sounds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SoundSetup {
    /// Volume of messages, zero to one.
    pub messages: f32,
    /// The altitude alerter sounds.
    pub altitude: bool,
    /// The minimums are called.
    pub minimums: bool,
    /// The loss of traffic is called.
    pub traffic_lost: bool,
}

impl Default for SoundSetup {
    fn default() -> Self {
        Self {
            messages: 0.8,
            altitude: true,
            minimums: true,
            traffic_lost: true,
        }
    }
}

/// How the time of day is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TimeFormat {
    /// Local, morning and afternoon.
    Twelve,
    /// Local, through the day.
    #[default]
    TwentyFour,
    /// Coordinated universal time.
    Utc,
}

/// The clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TimeSetup {
    /// The format.
    pub format: TimeFormat,
    /// Local time less universal time, minutes; none is by the longitude.
    pub offset_min: Option<i16>,
}

/// When the next waypoint is announced.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum NextWaypointAlarm {
    /// Never.
    Off,
    /// This far before it, nautical miles.
    Distance(f64),
    /// This long before it, seconds.
    Time(f64),
    /// When the turn is near.
    #[default]
    Turn,
}

/// The alarms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AlarmSetup {
    /// The destination is announced this far out, nautical miles.
    pub arrival_nm: Option<f64>,
    /// The next waypoint.
    pub next_waypoint: NextWaypointAlarm,
    /// Stored waypoints with a radius are announced.
    pub proximity: bool,
    /// Changing tanks is called for this often, minutes.
    pub fuel_tank_min: Option<u16>,
    /// Airspaces are announced, one switch per class.
    pub airspace: [bool; 6],
}

impl Default for AlarmSetup {
    fn default() -> Self {
        Self {
            arrival_nm: Some(1.0),
            next_waypoint: NextWaypointAlarm::Turn,
            proximity: true,
            fuel_tank_min: None,
            airspace: [true, true, true, true, true, false],
        }
    }
}

/// The bar along the top.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataBarSetup {
    /// The fields, left to right.
    pub fields: Vec<DataField>,
    /// How many of them are shown at most.
    pub most_fields: u8,
    /// The side of the button that splits the screen; none for the side of the page.
    pub mode_side: Option<Side>,
    /// A volume is shown on its radio for a moment after it changed.
    pub com_volume: bool,
    /// A knob works the volume and the squelch while a communication radio is tuned.
    pub com_shortcut: bool,
    /// The side of the transponder.
    pub transponder_side: Side,
    /// The side of the audio panel.
    pub audio_side: Side,
    /// The audio panel only shows its selections.
    pub audio_minimized: bool,
    /// A knob works the intercom's volume while the audio panel's window is open.
    pub audio_shortcut: bool,
    /// The side of the timer's button, when it is shown.
    pub timer: Option<Side>,
}

/// Fields the bar has at most.
pub const BAR_FIELDS: u8 = 8;

impl Default for DataBarSetup {
    fn default() -> Self {
        Self {
            fields: vec![
                DataField::Plan(PlanField::Waypoint),
                DataField::Plan(PlanField::Bearing),
                DataField::Plan(PlanField::Distance),
                DataField::Plan(PlanField::TimeEnroute),
                DataField::Flight(FlightField::GroundSpeed),
                DataField::Flight(FlightField::Track),
                DataField::Plan(PlanField::ArrivalTime),
                DataField::Plan(PlanField::DistanceToDestination),
            ],
            most_fields: 4,
            mode_side: None,
            com_volume: true,
            com_shortcut: false,
            transponder_side: Side::Left,
            audio_side: Side::Left,
            audio_minimized: false,
            audio_shortcut: false,
            timer: None,
        }
    }
}

/// Everything the pilot has set up.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Settings {
    /// Units.
    pub units: Units,
    /// The flight display.
    pub pfd: PfdSetup,
    /// The displays themselves.
    pub display: DisplaySetup,
    /// Sounds.
    pub sound: SoundSetup,
    /// The clock.
    pub time: TimeSetup,
    /// The alarms.
    pub alarms: AlarmSetup,
    /// The bar along the top.
    pub data_bar: DataBarSetup,
    /// The map.
    pub map: MapSetup,
    /// Terrain and traffic alerts.
    pub hazards: HazardSetup,
    /// The fields of the information page.
    pub info_fields: InfoFields,
}

/// The fields of the information page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoFields(pub Vec<DataField>);

impl Default for InfoFields {
    fn default() -> Self {
        Self(vec![
            DataField::Flight(FlightField::GroundSpeed),
            DataField::Flight(FlightField::Track),
            DataField::Flight(FlightField::GpsAltitude),
            DataField::Flight(FlightField::AboveGround),
            DataField::Fuel(FuelField::FlightTime),
            DataField::Flight(FlightField::GlideRatio),
            DataField::Place(PlaceField::Universal),
            DataField::Flight(FlightField::DensityAltitude),
        ])
    }
}
