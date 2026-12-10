//! Identities of the hub's interactive widgets and the commands the hub issues.

use sim_input::Control;
use sim_weather::WeatherPreset;

use crate::controls::KeyAction;
use crate::esc_menu::catalog::{AvionicsLayout, RateChoice, SceneryMode, SpawnMode};
use crate::esc_menu::{HubTab, Step};
use crate::vehicles::FreeFlightVehicle;

/// Tunable live weather parameter rows shown on `HubTab::Weather`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeatherParamId {
    /// Sea-level barometric pressure (QNH), hPa.
    Qnh,
    /// Surface air temperature, °C.
    Temp,
    /// Wind direction FROM, degrees true.
    WindDir,
    /// Wind speed, knots.
    WindSpd,
    /// Primary cloud deck coverage.
    CloudCov,
    /// Precipitation intensity & species.
    Precip,
    /// Horizontal visibility range.
    Visibility,
    /// Atmospheric turbulence EDR.
    Turbulence,
}

impl WeatherParamId {
    /// All custom weather parameters in display order.
    pub const ALL: [Self; 8] = [
        Self::Qnh,
        Self::Temp,
        Self::WindDir,
        Self::WindSpd,
        Self::CloudCov,
        Self::Precip,
        Self::Visibility,
        Self::Turbulence,
    ];

    /// Short UI label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Qnh => "QNH",
            Self::Temp => "TEMP",
            Self::WindDir => "WIND DIR",
            Self::WindSpd => "WIND SPD",
            Self::CloudCov => "CLOUDS",
            Self::Precip => "PRECIP",
            Self::Visibility => "VIS",
            Self::Turbulence => "TURB",
        }
    }
}

/// What the app must do in response to the hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    /// Close the hub.
    Resume,
    /// Restart the active flight.
    Restart,
    /// Exit the event loop.
    Quit,
    /// Leave the scripted scenario for hand flying.
    TakeManualControl,
    /// Scrub back along the rewind timeline by this many simulated seconds.
    Rewind {
        /// Requested rewind span.
        seconds: u32,
    },
    /// Scrub forward, to the live frontier, or to a point along the rewind timeline.
    Scrub(TimelineScrub),
    /// Set the simulation rate.
    Rate(RateChoice),
    /// Cycle the sky time mode.
    Sky(Step),
    /// Cycle the Hillaire atmosphere preset.
    Atmosphere(Step),
    /// Cycle the atmosphere surface wind preset.
    AtmosphereWind(Step),
    /// Step the exposure compensation bias.
    Exposure(Step),
    /// Set the instrument fit.
    Layout(AvionicsLayout),
    /// Toggle the docked PFD panel on/off.
    TogglePfd,
    /// Toggle the docked HSI panel on/off.
    ToggleHsi,
    /// Toggle the conformal HUD overlay on/off.
    ToggleHud,
    /// Toggle the 3D cockpit airframe geometry on/off.
    ToggleCockpitInterior,
    /// Set the tile source.
    Scenery(SceneryMode),
    /// Paste clipboard contents into the Google 3D Tiles BYOK draft key field.
    PasteGoogleKey,
    /// Apply the Google 3D Tiles BYOK draft key for the current session.
    ApplyGoogleKey,
    /// Clear and zeroize the active Google 3D Tiles BYOK key and draft buffer.
    ClearGoogleKey,
    /// Show registry vehicle `index` in the hangar preview.
    PreviewVehicle(usize),
    /// Fly registry airframe `vehicle`, on flight-dynamics `mode` when the operator chose
    /// one.
    ApplyVehicle {
        /// Registry index.
        vehicle: usize,
        /// Chosen free-flight plant, if any.
        mode: Option<FreeFlightVehicle>,
    },
    /// Return the hangar preview camera to its starting orbit.
    ResetHangarView,
    /// Toggle the hangar turntable.
    ToggleAutoRotate,
    /// Select livery `index` on the currently previewed hangar airframe.
    SelectLivery(usize),
    /// Reload/import external livery or variant pack from environment path.
    ImportExternalLivery,
    /// Spawn the currently previewed aircraft on an airport apron stand as a ground NPC.
    SpawnGroundNpc,
    /// Clear all spawned non-player aircraft.
    ClearNpcs,
    /// Spawn at a catalog aerodrome.
    Spawn {
        /// Catalog aerodrome index.
        aerodrome: usize,
        /// Runway end index within it.
        runway: usize,
        /// Where at the aerodrome.
        mode: SpawnMode,
    },
    /// Launch catalog scenario `index`.
    LaunchScenario(usize),
    /// Step the control preset.
    Preset(Step),
    /// Return the control preset to the vehicle default.
    PresetAuto,
    /// Rebind `control` to the next moved axis.
    RebindAxis(Control),
    /// Invert `control`'s axes.
    InvertAxis(Control),
    /// Step `control`'s deadzone.
    Deadzone(Control, Step),
    /// Step `control`'s expo.
    Expo(Control, Step),
    /// Rebind the key of an action to the next pressed key.
    RebindKey(KeyAction),
    /// Select a curated weather preset.
    WeatherPreset(WeatherPreset),
    /// Toggle dynamic time-evolving fronts/convection.
    ToggleWeatherDynamic,
    /// Sync aircraft Kollsman altimeter to local sea-level QNH.
    SyncWeatherQnh,
    /// Toggle pitot tube electric heat.
    TogglePitotHeat,
    /// Toggle carburetor heat / alternate air.
    ToggleCarbHeat,
    /// Toggle airframe & prop de-ice system.
    ToggleAirframeDeice,
    /// Cycle windshield wiper (`Off -> Intermittent -> Slow -> Fast`).
    CycleWiperMode,
    /// Toggle heated spinning Clear View Screen disc.
    ToggleClearViewScreen,
    /// Toggle hydrophobic windshield rain repellent.
    ToggleRainRepellent,
    /// Step a live custom weather parameter up or down.
    StepWeatherParam(WeatherParamId, Step),
}

/// A move along the rewind timeline other than a step back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimelineScrub {
    /// Forward by this many simulated seconds, toward the live frontier.
    Forward(u32),
    /// Back to the live frontier, exactly as it was left.
    Live,
    /// To this many thousandths of the buffered history (`0` oldest, `1000` newest).
    Permille(u16),
}

/// A vector glyph a widget shows instead of text the panel glyph pack cannot draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidgetIcon {
    /// Text only.
    #[default]
    None,
    /// `<`, the previous value.
    ChevronLeft,
    /// `>`, the next value.
    ChevronRight,
    /// `-`, step down.
    Minus,
    /// `+`, step up.
    Plus,
}

/// Every interactive element of the hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    /// A tab in the bar.
    Tab(HubTab),
    /// Close the hub.
    Resume,
    /// Take manual control of the scenario.
    TakeControl,
    /// Restart the flight.
    Restart,
    /// Quit.
    Quit,
    /// Scrub back this many seconds.
    Rewind(u32),
    /// Scrub forward or to the live frontier.
    Scrub(TimelineScrub),
    /// The rewind timeline bar; a click scrubs to the clicked point.
    TimelineBar,
    /// A simulation-rate chip.
    Rate(RateChoice),
    /// Sky ephemeris arrows.
    Sky(Step),
    /// Atmosphere preset arrows.
    Atmosphere(Step),
    /// Surface wind preset arrows.
    AtmosphereWind(Step),
    /// Exposure compensation arrows.
    Exposure(Step),
    /// An avionics-layout chip.
    Layout(AvionicsLayout),
    /// Toggle PFD panel chip.
    TogglePfd,
    /// Toggle HSI panel chip.
    ToggleHsi,
    /// Toggle conformal HUD chip.
    ToggleHud,
    /// Toggle 3D cockpit interior chip.
    ToggleCockpitInterior,
    /// A scenery chip.
    Scenery(SceneryMode),
    /// Masked Google 3D Tiles BYOK API key entry box.
    GoogleKeyField,
    /// Paste clipboard text into the Google 3D Tiles BYOK API key box.
    GoogleKeyPaste,
    /// Apply the entered Google 3D Tiles BYOK API key for the current session.
    GoogleKeyApply,
    /// Clear and zeroize the Google 3D Tiles BYOK API key.
    GoogleKeyClear,
    /// A registry row (registry index).
    VehicleRow(usize),
    /// Hangar turntable toggle.
    AutoRotate,
    /// Reset the hangar preview camera.
    ResetView,
    /// A selectable tail livery chip on the previewed hangar airframe.
    LiveryChoice(usize),
    /// Import external livery / variant pack chip in the hangar.
    ImportLivery,
    /// Spawn the previewed aircraft onto a ground apron stand as an NPC.
    SpawnGroundNpc,
    /// Clear all active non-player aircraft.
    ClearNpcs,
    /// A flight-dynamics mode chip of the selected airframe.
    VehicleMode(FreeFlightVehicle),
    /// Fly the selected vehicle.
    ApplyVehicle,
    /// The aerodrome search box.
    Search,
    /// An aerodrome row (catalog index).
    AerodromeRow(usize),
    /// A runway-end chip.
    RunwayEnd(usize),
    /// A spawn-mode chip.
    SpawnChoice(SpawnMode),
    /// Spawn at the selection.
    SpawnHere,
    /// A scenario row (catalog index).
    ScenarioRow(usize),
    /// Launch the selected scenario.
    Launch,
    /// Preset arrows.
    Preset(Step),
    /// Return to the automatic preset.
    PresetAuto,
    /// Rebind a control's axis.
    AxisRebind(Control),
    /// Invert a control's axes.
    AxisInvert(Control),
    /// Step a control's deadzone.
    Deadzone(Control, Step),
    /// Step a control's expo.
    Expo(Control, Step),
    /// Rebind an action's key.
    KeyRebind(KeyAction),
    /// Select a weather preset chip.
    WeatherPreset(WeatherPreset),
    /// Toggle dynamic weather evolution.
    WeatherDynamic,
    /// Sync barometric QNH chip.
    WeatherSyncQnh,
    /// Toggle pitot heat chip.
    WeatherPitotHeat,
    /// Toggle carburetor heat chip.
    WeatherCarbHeat,
    /// Toggle de-ice chip.
    WeatherDeice,
    /// Cycle windshield wiper chip.
    WeatherWiper,
    /// Toggle Clear View Screen chip.
    WeatherClearView,
    /// Toggle rain repellent chip.
    WeatherRepellent,
    /// Step a custom weather parameter row.
    WeatherParam(WeatherParamId, Step),
}

impl WidgetId {
    /// The command a widget issues on its own, without hub selections.
    #[must_use]
    pub const fn command(self) -> Option<MenuCommand> {
        Some(match self {
            Self::Resume => MenuCommand::Resume,
            Self::TakeControl => MenuCommand::TakeManualControl,
            Self::Restart => MenuCommand::Restart,
            Self::Quit => MenuCommand::Quit,
            Self::Rewind(seconds) => MenuCommand::Rewind { seconds },
            Self::Scrub(scrub) => MenuCommand::Scrub(scrub),
            Self::Rate(rate) => MenuCommand::Rate(rate),
            Self::Sky(step) => MenuCommand::Sky(step),
            Self::Atmosphere(step) => MenuCommand::Atmosphere(step),
            Self::AtmosphereWind(step) => MenuCommand::AtmosphereWind(step),
            Self::Exposure(step) => MenuCommand::Exposure(step),
            Self::Layout(layout) => MenuCommand::Layout(layout),
            Self::TogglePfd => MenuCommand::TogglePfd,
            Self::ToggleHsi => MenuCommand::ToggleHsi,
            Self::ToggleHud => MenuCommand::ToggleHud,
            Self::ToggleCockpitInterior => MenuCommand::ToggleCockpitInterior,
            Self::Scenery(mode) => MenuCommand::Scenery(mode),
            Self::GoogleKeyPaste => MenuCommand::PasteGoogleKey,
            Self::GoogleKeyApply => MenuCommand::ApplyGoogleKey,
            Self::GoogleKeyClear => MenuCommand::ClearGoogleKey,
            Self::AutoRotate => MenuCommand::ToggleAutoRotate,
            Self::ResetView => MenuCommand::ResetHangarView,
            Self::LiveryChoice(index) => MenuCommand::SelectLivery(index),
            Self::ImportLivery => MenuCommand::ImportExternalLivery,
            Self::SpawnGroundNpc => MenuCommand::SpawnGroundNpc,
            Self::ClearNpcs => MenuCommand::ClearNpcs,
            Self::Preset(step) => MenuCommand::Preset(step),
            Self::PresetAuto => MenuCommand::PresetAuto,
            Self::AxisRebind(control) => MenuCommand::RebindAxis(control),
            Self::AxisInvert(control) => MenuCommand::InvertAxis(control),
            Self::Deadzone(control, step) => MenuCommand::Deadzone(control, step),
            Self::Expo(control, step) => MenuCommand::Expo(control, step),
            Self::KeyRebind(action) => MenuCommand::RebindKey(action),
            Self::WeatherPreset(preset) => MenuCommand::WeatherPreset(preset),
            Self::WeatherDynamic => MenuCommand::ToggleWeatherDynamic,
            Self::WeatherSyncQnh => MenuCommand::SyncWeatherQnh,
            Self::WeatherPitotHeat => MenuCommand::TogglePitotHeat,
            Self::WeatherCarbHeat => MenuCommand::ToggleCarbHeat,
            Self::WeatherDeice => MenuCommand::ToggleAirframeDeice,
            Self::WeatherWiper => MenuCommand::CycleWiperMode,
            Self::WeatherClearView => MenuCommand::ToggleClearViewScreen,
            Self::WeatherRepellent => MenuCommand::ToggleRainRepellent,
            Self::WeatherParam(param, step) => MenuCommand::StepWeatherParam(param, step),
            Self::Tab(_)
            | Self::GoogleKeyField
            | Self::VehicleRow(_)
            | Self::ApplyVehicle
            | Self::VehicleMode(_)
            | Self::TimelineBar
            | Self::Search
            | Self::AerodromeRow(_)
            | Self::RunwayEnd(_)
            | Self::SpawnChoice(_)
            | Self::SpawnHere
            | Self::ScenarioRow(_)
            | Self::Launch => return None,
        })
    }
}
