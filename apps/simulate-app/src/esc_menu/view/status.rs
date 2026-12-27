//! What the hub shows of the flight, the app, and the control scheme.

use sim_core::ControlInputs;
use sim_weather::WeatherPreset;

use crate::controls::{
    AxisRow, CaptureTarget, ControlPreset, InputSource, KeyAction, VehicleClass,
};
use crate::esc_menu::catalog::{AvionicsLayout, RateChoice, SceneryMode};
use crate::flight::PacingStats;
use crate::vehicles::FreeFlightVehicle;

/// Control-scheme state the Controls tab and hangar show.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlsStatus {
    /// Preset in force.
    pub preset: ControlPreset,
    /// Whether it follows the vehicle class.
    pub automatic: bool,
    /// Per-control bindings and tuning.
    pub rows: Vec<AxisRow>,
    /// Key label bound to each action.
    pub keys: Vec<(KeyAction, String)>,
    /// Pending rebind.
    pub capture: Option<CaptureTarget>,
    /// Controls as last commanded by any device.
    pub live: ControlInputs,
    /// Device that last moved a control.
    pub source: InputSource,
    /// Connected controller name.
    pub controller: Option<String>,
    /// Whether the X500 remote-control bridge listener is enabled.
    pub remote_control_enabled: bool,
    /// Current remote-control authority state label (`LOCAL`, `REMOTE`, `HANDOVER`, `LINK LOSS`).
    pub remote_control_authority: String,
    /// Bound remote-control address when enabled.
    pub remote_control_addr: Option<String>,
}

impl Default for ControlsStatus {
    fn default() -> Self {
        Self {
            preset: ControlPreset::default_for(VehicleClass::FixedWing),
            automatic: true,
            rows: Vec::new(),
            keys: Vec::new(),
            capture: None,
            live: ControlInputs::default(),
            source: InputSource::Keyboard,
            controller: None,
            remote_control_enabled: false,
            remote_control_authority: "LOCAL".to_owned(),
            remote_control_addr: None,
        }
    }
}

/// What the hub shows besides its fixed labels.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuStatus {
    /// Rolling real-time pacing of the simulation.
    pub pacing: PacingStats,
    /// Interactive presentation preferences for this session.
    pub(crate) presentation: crate::cockpit_rig::PresentationSettings,
    /// Last live window measurements, separate from simulation pacing.
    pub(crate) performance: Option<crate::cockpit_rig::Performance>,
    /// Simulated seconds the rewind history covers.
    pub history_s: f64,
    /// Simulated seconds the shown flight is behind the newest history (`0` at the live
    /// frontier).
    pub rewind_offset_s: f64,
    /// Guidance host rewind/reset generation.
    pub epoch: u32,
    /// The live optical preview has no reader. The exposure clock still runs.
    pub sensor_preview_idle: bool,
    /// `30 Hz` sensor-slot frames rendered so far.
    pub sensor_frames: u64,
    /// Simulated seconds of the latest sensor exposure, once one rendered.
    pub sensor_last_s: Option<f64>,
    /// Active scenario or `FREE FLIGHT`.
    pub scenario: String,
    /// Whether a scripted scenario is flying (manual takeover is offered).
    pub scenario_active: bool,
    /// Active airport code.
    pub airport: String,
    /// Active vehicle.
    pub aircraft: String,
    /// Free-flight plant flying now, if any.
    pub active_vehicle: Option<FreeFlightVehicle>,
    /// Active sky time mode.
    pub sky: String,
    /// Active atmosphere preset label.
    pub atmosphere: String,
    /// Active surface wind preset label.
    pub wind: String,
    /// Active camera exposure bias readout (for example `"+0.00 EV"`).
    pub exposure: String,
    /// Whether the simulation clock is paused under the hub.
    pub paused: bool,
    /// Simulation rate selected for when the hub closes.
    pub rate: RateChoice,
    /// Instrument fit.
    pub layout: AvionicsLayout,
    /// Cockpit display and camera settings.
    pub cockpit: CockpitStatus,
    /// Tile source.
    pub scenery: SceneryMode,
    /// Hangar turntable on.
    pub auto_rotate: bool,
    /// Liveries and avionics in the hangar.
    pub hangar: HangarStatus,
    /// Number of currently active non-player aircraft (ground + flying NPCs).
    pub npc_count: usize,
    /// True while a Google 3D Tiles BYOK key is active in session memory.
    pub google_key_active: bool,
    /// Current status of the OTW Google Photorealistic 3D Tiles streamer.
    pub google_3dtiles_status: sim_maplibre::GoogleTilesStatus,
    /// Control scheme.
    pub controls: ControlsStatus,
    /// Live 4D atmospheric weather, dead-reckoning, icing, and anti-ice telemetry.
    pub weather: WeatherStatus,
    /// Airport runway lighting, tower step override, and COM1 PCL readout.
    pub airport_lighting: AirportLightingUiStatus,
}

/// Airport runway lighting & FAA AIM 2-1-8 PCL readout shown in `1 FLIGHT & TIMELINE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirportLightingUiStatus {
    /// Tower / instructor override label (`AUTO`, `OFF`, `STEP 1`..`STEP 5`).
    pub tower_label: String,
    /// Tuned cockpit COM1 frequency string (`"122.800"`).
    pub com1_mhz: String,
    /// Active PCL state or published frequency (`"PCL HIGH 15M"`, `"PCL 118.325"`, `"NO PCL"`).
    pub pcl_state: String,
    /// Active illuminated light groups summary (`"ACTIVE EDGE VGSI"`, `"ACTIVE NONE"`).
    pub summary: String,
}

impl Default for AirportLightingUiStatus {
    fn default() -> Self {
        Self {
            tower_label: "AUTO".to_owned(),
            com1_mhz: "122.800".to_owned(),
            pcl_state: "NO PCL".to_owned(),
            summary: "ACTIVE NONE".to_owned(),
        }
    }
}

/// Live weather briefing, custom controls, and icing telemetry shown in `6 WEATHER`.
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherStatus {
    /// Active weather preset or `Custom`.
    pub preset: WeatherPreset,
    /// Whether time-varying fronts, squalls, and storm advection advance with UTC.
    pub dynamic_evolution: bool,
    /// Station and observation time, or the reason simulated weather is in use.
    pub live_status: Option<String>,
    /// Station METAR for live weather or synthesized ICAO report for local weather.
    pub metar: String,
    /// Local outside air temperature, °C.
    pub oat_c: f64,
    /// Local dewpoint temperature, °C.
    pub dewpoint_c: f64,
    /// Local reduced sea-level pressure (QNH), hPa.
    pub qnh_hpa: f64,
    /// Aircraft Kollsman barometric reference, hPa.
    pub altimeter_hpa: f64,
    /// Local ICAO density altitude, feet.
    pub density_alt_ft: f64,
    /// Local wind direction FROM, true degrees.
    pub wind_dir_deg: f64,
    /// Local wind speed, knots.
    pub wind_speed_kt: f64,
    /// Wind correction angle for current heading & TAS, degrees.
    pub wca_deg: f64,
    /// Predicted/current groundspeed from wind triangle, knots.
    pub groundspeed_kt: f64,
    /// Surface/local visibility, kilometres.
    pub visibility_km: f64,
    /// Precipitation & storm label (`NONE`, `RAIN`, `FZRA`, `SNOW`, `HAIL`).
    pub precip_label: String,
    /// ICAO GRF runway condition description.
    pub runway_condition: String,
    /// ICAO Runway Condition Code (`0..=6`).
    pub rcr_code: u8,
    /// Leading-edge wing ice accretion thickness, mm.
    pub wing_ice_mm: f64,
    /// Active icing/hazard caution string.
    pub icing_warning: String,
    /// Pitot electric heater switch.
    pub pitot_heat: bool,
    /// Carburetor heat / alternate induction air switch.
    pub carb_heat: bool,
    /// Airframe & propeller de-ice system switch.
    pub airframe_deice: bool,
    /// Whether the active aircraft physically has a windshield wiper installed.
    pub has_wiper: bool,
    /// Whether the active aircraft has a spinning Clear View Screen installed.
    pub has_clear_view_screen: bool,
    /// Mechanical windshield wiper operating mode.
    pub wiper_mode: sim_render::WindshieldWiperMode,
    /// Heated spinning Clear View Screen rotary optical disc toggle.
    pub clear_view_screen: bool,
    /// Hydrophobic pneumatic windshield rain repellent toggle.
    pub rain_repellent: bool,
    /// Custom/active primary cloud coverage percentage (`0..=100`).
    pub cloud_coverage_pct: u8,
    /// Surface precipitation rate, mm/h.
    pub precip_rate_mm_h: f64,
    /// Atmospheric turbulence EDR (`0.0..=0.8`).
    pub turbulence_edr: f64,
}

impl Default for WeatherStatus {
    fn default() -> Self {
        Self {
            preset: WeatherPreset::ClearIsa,
            live_status: None,
            dynamic_evolution: true,
            metar: "KDOV 000000Z 00000KT 10SM CLR 15/M05 A2992 Q1013".to_owned(),
            oat_c: 15.0,
            dewpoint_c: -5.0,
            qnh_hpa: 1_013.25,
            altimeter_hpa: 1_013.25,
            density_alt_ft: 0.0,
            wind_dir_deg: 0.0,
            wind_speed_kt: 0.0,
            wca_deg: 0.0,
            groundspeed_kt: 100.0,
            visibility_km: 100.0,
            precip_label: "NONE".to_owned(),
            runway_condition: "DRY".to_owned(),
            rcr_code: 6,
            wing_ice_mm: 0.0,
            icing_warning: "CLEAR".to_owned(),
            pitot_heat: false,
            carb_heat: false,
            airframe_deice: false,
            has_wiper: false,
            has_clear_view_screen: false,
            wiper_mode: sim_render::WindshieldWiperMode::Off,
            clear_view_screen: false,
            rain_repellent: false,
            cloud_coverage_pct: 0,
            precip_rate_mm_h: 0.0,
            turbulence_edr: 0.0,
        }
    }
}

impl MenuStatus {
    pub(super) fn sensor_readout(&self) -> String {
        if self.sensor_preview_idle {
            "PREVIEW IDLE".to_owned()
        } else {
            format!("SENSOR {}", self.sensor_frames)
        }
    }
}

impl Default for MenuStatus {
    fn default() -> Self {
        Self {
            pacing: PacingStats::default(),
            presentation: Default::default(),
            performance: None,
            history_s: 0.0,
            rewind_offset_s: 0.0,
            epoch: 0,
            sensor_frames: 0,
            sensor_preview_idle: false,
            sensor_last_s: None,
            scenario: "FREE FLIGHT".to_owned(),
            scenario_active: false,
            airport: String::new(),
            aircraft: String::new(),
            active_vehicle: None,
            sky: String::new(),
            atmosphere: "FAIR CUMULUS".to_owned(),
            wind: "BREEZE 9 KT".to_owned(),
            exposure: "+0.00 EV".to_owned(),
            paused: false,
            rate: RateChoice::Real,
            layout: AvionicsLayout::FullGlass,
            cockpit: crate::esc_menu::view::CockpitStatus {
                show_pfd: true,
                show_hsi: true,
                show_hud: true,
                show_cockpit_interior: true,
                glance: true,
                storm_radars: None,
                flat_page: None,
                jammer: None,
            },
            scenery: SceneryMode::Online,
            auto_rotate: true,
            hangar: HangarStatus::default(),
            npc_count: 0,
            google_key_active: false,
            google_3dtiles_status: sim_maplibre::GoogleTilesStatus::Disabled,
            controls: ControlsStatus::default(),
            weather: WeatherStatus::default(),
            airport_lighting: AirportLightingUiStatus::default(),
        }
    }
}

/// Liveries and avionics of the airframes in the hangar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HangarStatus {
    /// Selectable `(tail_code, name)` liveries of the previewed airframe.
    pub liveries: Vec<(String, String)>,
    /// Index of the active livery on the previewed airframe.
    pub livery_index: Option<usize>,
    /// Display label of the active livery on the previewed airframe.
    pub livery_name: Option<String>,
    /// What the avionics installed in each airframe of the catalog are called, in its order.
    pub avionics: Vec<Option<String>>,
    /// Which aircraft the program could not bring, and why.
    pub missing: Vec<String>,
}

/// Current values for the cockpit controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CockpitStatus {
    /// Whether the docked PFD panel is visible.
    pub show_pfd: bool,
    /// Whether the docked HSI panel is visible.
    pub show_hsi: bool,
    /// Whether the conformal HUD overlay is visible.
    pub show_hud: bool,
    /// Whether the 3D cockpit airframe is visible in Cockpit mode.
    pub show_cockpit_interior: bool,
    /// Whether a touch glance returns to the nose automatically.
    pub glance: bool,
    /// The storm radars' panels, on a type that carries them.
    pub storm_radars: Option<crate::flight::StormRadarControls>,
    /// Whether the flat page of the cockpit is open, on an aircraft whose systems give it
    /// one.
    pub flat_page: Option<bool>,
    /// The jammer set up around an aircraft whose receivers one can spoil.
    pub jammer: Option<crate::flight::Jammer>,
}
