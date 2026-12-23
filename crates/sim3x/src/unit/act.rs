//! What pressing something on the screen does.

mod entry;
mod hazards;
mod radio;

use sim_glass::Rect;

use sim3x_avionics::Command;
use sim3x_avionics::calendar::Date;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Airspace, NavPoint, PointKind, ProcedureKind};
use sim3x_avionics::suite::fms::PlanEdit;
use sim3x_avionics::suite::settings::DataField;

pub(crate) use entry::{Entry, KeyCap, NumberFor, Pad, PlaceFor, PointFor, TextFor};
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

/// Changing a flight plan on the map.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DraftAct {
    /// Begins with the plan being worked on.
    Begin,
    /// Touches the map: selects a leg, or enters what is there. Dragging a leg moves it.
    Touch,
    /// Enters a waypoint.
    Insert(Box<NavPoint>),
    /// Makes the changes in the plan.
    Save,
    /// Forgets them.
    Cancel,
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

/// A window about a flight plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlanWindow {
    /// What can be done with a point of the plan being worked on.
    Point(usize),
    /// What can be done with a plan in memory.
    Options(usize),
    /// A plan in memory, to be changed.
    Stored(usize),
    /// What can be done with the approach in the active plan.
    Approach,
}

/// A window about the memory card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardWindow {
    /// A flight plan to import, and how that went.
    Plans,
    /// A file of user waypoints to import, and how that went.
    Points,
    /// How writing a file went.
    Written,
}

/// Waypoints to choose from, and what the chosen one is for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    pub(crate) title: &'static str,
    pub(crate) what: PointFor,
    pub(crate) points: Vec<NavPoint>,
}

/// A window about a waypoint, or something else the database knows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PointWindow {
    /// Several waypoints that what was typed may mean.
    Found(Box<Found>),
    /// What is known of an airspace.
    Airspace(Box<Airspace>),
    /// What is known of a frequency beyond its service: a title and lines beneath it.
    Frequency(String, Vec<String>),
    /// The frequencies of whoever controls an airspace.
    Controllers(Box<Airspace>),
    /// A stored waypoint, to be changed, by its name.
    User(String),
    /// The symbols it can have.
    Symbols(String),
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
    Radio(RadioWindow),
    Messages,
    BarField(usize),
    InfoField(usize),
    SetupMenu,
    Setup(Setup),
    Tool(Tool),
    Direct,
    Vnav,
    Plan(PlanWindow),
    Card(CardWindow),
    Point(PointWindow),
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
    /// Changes the flight plan being worked on.
    Edit(PlanEdit),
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
    /// Closes every window, down to a stored flight plan being worked on.
    CloseAll,
    /// Presses a key of the keypad.
    Key(KeyCap),
    /// Works the map.
    Map(MapAct),
    /// Changes a flight plan on the map.
    Draft(DraftAct),
    /// A list: dragging scrolls it, as far as this many pixels.
    Scroll(ListId, u32),
    /// A slider: it goes to where the finger is.
    Slide(Slider),
    /// Turns to a tab.
    Tab(Tabs, usize),
    /// Opens the direct-to window on what the pilot is looking at.
    DirectTo,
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
    /// The leg of the plan being changed that ends at the index.
    Leg(usize),
    /// A list, and how far it scrolls.
    List(ListId, u32),
    /// A slider, and where it stands.
    Slider(Slider, Rect),
    /// Something that does not move.
    Nothing,
}
