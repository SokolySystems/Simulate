//! What pressing something on the screen does.

mod hazards;
mod radio;

use sim_glass::Rect;

use sim3x_avionics::Command;
use sim3x_avionics::calendar::Date;
use sim3x_avionics::command::TunerId;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind, ProcedureKind};
use sim3x_avionics::suite::radios::Band;
use sim3x_avionics::suite::settings::DataField;

pub(crate) use hazards::{HazardAct, HazardWindow, WeatherChoice};
pub(crate) use radio::{Channel, RadioWindow};

use super::level::Level;

/// A page of the multi-function side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Map,
    Charts,
    Waypoint,
    Plan,
    Weather,
    Terrain,
    Traffic,
    Info,
    Engine,
    Checklists,
    Nearest(Nearest),
}

/// A page of what is nearest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Nearest {
    Airport,
    Weather,
    Vor,
    Ndb,
    Fix,
    VisualPoint,
    User,
    City,
    Centre,
    FlightService,
    Airspace,
}

/// A page of the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Setup {
    DataBar,
    Display,
    Sound,
    Units,
    Time,
    Map,
    Position,
    Alarms,
    Airspace,
    Pfd,
    Transponder,
    Autopilot,
    Director,
    Navigation,
    Keyboard,
}

/// A tool of the main menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tool {
    StoredPlans,
    UserPoints,
    TrackLog,
    FlightLog,
    WeightBalance,
    Databases,
    /// The other tools.
    More,
    /// Half of the screen dark and dead, to wipe it: the right one, or the left.
    Cleaning {
        right: bool,
    },
    /// The crew alerts, more than fit beside the compass.
    CrewAlerts,
    FlowCalibration,
    /// The path of a flight, by its line in the log, seen from this many steps nearer.
    FlightMap(usize, i32),
    /// What of the track to save.
    SaveTrack(SavePart),
    /// A saved track.
    SavedTrack(usize),
    /// The waypoint that has just been marked.
    Marked,
}

/// Which part of the flown track is to be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SavePart {
    Entire,
    PastDay,
    PastWeek,
    /// A flight, by its line in the log.
    Flight(usize),
    /// From one day through another.
    Dates([Date; 2]),
}

/// What a number typed on a keypad is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NumberFor {
    FuelRemaining,
    FuelUsed,
    ActualFuel,
    Station(usize),
    /// The fuel to plan the load with.
    LoadedFuel,
    ProximityRadius(usize),
    TrackEvery,
    VectorLength,
    LimitAt(usize),
    VnavAltitude,
    VnavRate,
    VnavBefore,
    ArrivalAlarm,
    WaypointDistance,
    TransitionDistance,
    TankInterval,
    TankFuel,
    FlowAdjustment,
    DirectCourse,
}

/// What a waypoint found on a keypad is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointFor {
    /// Flying direct to it.
    Direct,
    /// Putting it before a point of the plan.
    Insert(usize),
    /// Looking at it.
    Look,
    /// Tuning a radio to one of its frequencies.
    Tune(TunerId),
    /// Putting a proximity circle around it.
    Proximity,
    /// Telling the satellite receiver that the aircraft is there.
    Location,
}

/// What a text typed on a keypad is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TextFor {
    FlightId,
    /// The name of a frequency of the crew's own.
    FrequencyName(usize),
    PlanName(usize),
    UserName(Box<str>),
    TrackName(usize),
    SearchName,
    SearchCity,
    Airway(usize),
}

/// What is being entered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Entry {
    Heading,
    Altitude,
    Baro,
    Course,
    /// The course held through the active waypoint.
    Obs,
    Minimums,
    Code,
    Frequency(TunerId),
    /// A frequency of the crew's own.
    OwnFrequency(usize, Band),
    Number(NumberFor),
    Point(PointFor),
    Text(TextFor),
}

/// A key of a keypad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyCap {
    Type(char),
    Backspace,
    /// Changes the sign.
    Sign,
    Enter,
    /// Enters a frequency and puts it into use.
    Transfer,
    /// Enters a code and identifies.
    EnterIdent,
}

/// What a map does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MapAct {
    /// Zooms in, or out when negative, by steps.
    Zoom(i32),
    /// Follows the aircraft again.
    Recentre,
    /// North up, or as set.
    ToggleNorth,
    /// Looks at what lies here; dragging pans.
    Look,
    /// Looks at another thing at the same place, so many further on.
    TurnFeature(i32),
    /// Measures a distance.
    Measure,
    /// Measures it from here.
    Reference(LatLon),
    /// Removes so many steps of what the map shows.
    Declutter(u8),
    /// Looks at a place.
    Go(LatLon),
}

/// A tab of a page, a window or a list, by its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tabs {
    Waypoint,
    Runway,
    Weather,
    Info,
    Engine,
    Chart,
    MapSetup,
    Audio,
    Find,
    Procedures,
    Plan,
    Sky(WeatherChoice),
    UserPoints,
}

/// A list that scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ListId {
    /// The page's own.
    Page,
    /// The window's on top.
    Popup,
    /// The small window beside the compass, by its place.
    Inset(usize),
}

/// Something set by sliding a finger along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Slider {
    Backlight,
    MessageVolume,
    /// A volume of the radios or the intercom.
    Volume(Level),
}

/// A choice between named things.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Choices {
    pub(crate) title: String,
    pub(crate) options: Vec<(String, Act)>,
    pub(crate) chosen: Option<usize>,
}

/// What is known of something on the map.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Told {
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    /// Names and values.
    pub(crate) facts: Vec<(&'static str, String)>,
    pub(crate) text: String,
    /// The points it leads to.
    pub(crate) points: Vec<NavPoint>,
}

/// A keypad and what has been typed on it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pad {
    pub(crate) entry: Entry,
    pub(crate) typed: String,
    /// The character the next one replaces, counted from the first.
    pub(crate) cursor: usize,
    /// What is shown is the present value: the first key replaces it.
    pub(crate) fresh: bool,
}

/// Something over the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Popup {
    PfdOptions,
    MainMenu,
    PageMenu,
    /// The menu of the window beneath it.
    WindowMenu,
    SelectPage,
    ModeController,
    Timer,
    Audio,
    FindFrequency(TunerId),
    Radio(RadioWindow),
    Messages,
    BarField(usize),
    InfoField(usize),
    SetupMenu,
    Setup(Setup),
    Tool(Tool),
    Direct,
    Vnav,
    PlanPoint(usize),
    /// The procedures of a kind at an airport.
    Procedures {
        airport: String,
        kind: ProcedureKind,
    },
    Procedure {
        airport: String,
        key: String,
    },
    Checklist(usize),
    LeanAssist,
    Hazard(HazardWindow),
    Find(PointFor),
    /// What is known of something on the map.
    Feature(Box<Told>),
    Choices(Box<Choices>),
    /// Asks before doing something.
    Confirm {
        question: String,
        act: Box<Act>,
    },
    Pad(Pad),
}

impl Popup {
    /// Asks `question` and does `act` when the answer is yes.
    pub(crate) fn asking(question: impl Into<String>, act: Act) -> Self {
        Self::Confirm {
            question: question.into(),
            act: Box::new(act),
        }
    }
}

/// What pressing something does.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    /// Nothing: what lies beneath is not reached.
    Nothing,
    /// Asks the avionics for something.
    Send(Command),
    /// Asks, and closes the window.
    SendClose(Command),
    /// Several of these, in order.
    All(Vec<Act>),
    /// Splits the screen or joins it.
    ToggleSplit,
    /// Turns to a page, joining no screens.
    Show(Page),
    /// Opens a window over what is open.
    Open(Popup),
    /// Opens a window in the place of the one on top.
    Instead(Popup),
    /// Opens a keypad.
    Enter(Entry),
    /// Closes the window on top.
    Close,
    /// Closes every window.
    CloseAll,
    /// Presses a key of the keypad.
    Key(KeyCap),
    /// Works the map.
    Map(MapAct),
    /// A list: dragging scrolls it, as far as this many pixels.
    Scroll(ListId, u32),
    /// A slider: it goes to where the finger is.
    Slide(Slider),
    /// Turns to a tab.
    Tab(Tabs, usize),
    /// Takes a waypoint for what it was looked up for.
    Take(PointFor, Box<NavPoint>),
    /// Looks for a waypoint on the map.
    Pick(PointFor),
    /// Stops looking for one.
    PickNothing,
    /// The kind of landmark the present position is given from; none is the best there is.
    Landmark(Option<PointKind>),
    /// Puts a field in the bar or on the information page.
    Field(DataField),
    /// Changes the range of an inset map by steps.
    ZoomInset(usize, i32),
    /// Works what the display shows of the hazards.
    Hazard(HazardAct),
    /// Puts the accelerometer away that came up by itself.
    PutGAway,
    /// Writes a value on the keypad, to be entered.
    Fill(String),
    /// Leaves the page that shows the databases as power comes on.
    Continue,
}

/// What a moving finger moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Dragging {
    /// The map.
    Map,
    /// A list, and how far it scrolls.
    List(ListId, u32),
    /// A slider, and where it stands.
    Slider(Slider, Rect),
    /// Something that does not move.
    Nothing,
}
