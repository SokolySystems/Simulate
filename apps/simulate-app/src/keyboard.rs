use sim_core::MagnetoSwitch;
use sim_input::{Control, InputMapper};
use sim_scenario::ScenarioProfile;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::controls::{KeyAction, KeyBindings, THROTTLE_RATE_PER_S};
use crate::flight::Flight;
use crate::vehicles::FreeFlightVehicle;

mod auxiliary;
#[cfg(test)]
mod tests;

const FLAP_STEP: f64 = 1.0 / 3.0;
const MIXTURE_STEP: f64 = 0.10;

/// Discrete operator, viewport, time-scale, or aircraft system command triggered on key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CockpitAction {
    /// NAV receiver selection, tuning and OBS.
    Radio(crate::host_guidance::radio::Command),
    /// `Tab`: cycle `OperatorViewportMode` (`Cockpit`, `Chase`, `SensorAperture`, `ChartMap`, `VolumetricScene`).
    CycleViewport,
    /// `C`: cycle virtual camera (`Nose Nav`, `Belly Nadir`, `Pattern Window`, `Tower PTZ`, `Threshold Final`).
    CycleVirtualCamera,
    /// `K`: cycle home airport (`KDOV` Dover, `47N` Central Jersey, `KEWR` Newark Liberty) in free flight.
    CycleAirport,
    /// `V`: cycle free-flight vehicle (`C172`, `P-38G`, `Aviate X500`, `Aviate Fixed-Wing`, `Kinematic`).
    CycleVehicle,
    /// `H`: toggle glass-cockpit PFD/MFD/HSI dock visibility.
    ToggleInstruments,
    /// `F6`: toggle the docked PFD panel on/off independently.
    TogglePfd,
    /// `F7`: toggle the docked HSI panel on/off independently.
    ToggleHsi,
    /// `F8`: toggle the 3D cockpit airframe geometry in `Cockpit` view on/off.
    ToggleCockpitInterior,
    /// `U`: toggle the full-window conformal HUD.
    ToggleHud,
    /// `P`: cycle the avionics preset (gauges, single moving map, glass cockpit).
    CycleAvionicsPreset,
    /// `Space`: toggle `SimSupervisor` `Paused` / `RealTime`.
    TogglePause,
    /// `]`: cycle `SimSupervisor` time warp (`1x` → `2x` → `4x` → `1x`).
    CycleWarp,
    /// `L`: cycle the sky ephemeris time (`Auto` → `Live UTC` → `Dawn` → `Noon` → `Dusk` → `Night`).
    CycleSkyTime,
    /// `F`: extend flaps by one notch on JSBSim aircraft.
    FlapsDown,
    /// `G`: retract flaps by one notch on JSBSim aircraft.
    FlapsUp,
    /// `Y` / `[`: toggle retractable landing gear up/down on JSBSim aircraft.
    ToggleGear,
    /// `O`: toggle retractable or leading-edge landing lights on JSBSim aircraft.
    ToggleLandingLight,
    /// `M`: take manual control of a scripted scenario; in free flight, cycle piston
    /// ignition magnetos (`Both` → `Left` → `Right` → `Off` → `Both`).
    CycleMagnetos,
    /// `R`: enrich fuel mixture (`+10%`).
    MixtureRich,
    /// `T`: lean fuel mixture (`-10%`).
    MixtureLean,
    /// `N`: cycle onboard sensor realism (`Realistic` → `Degraded navigation` → `Ideal`).
    CycleSensorRealism,
    /// `J`: expand the top-right EFB moving map into the EFB tablet, or minimize it again.
    ToggleEfb,
    /// `Q`: toggle the switch that only this type has: the yaw damper of the WP-3D, or the
    /// `CLOSED` hold valve of the P-38G's hydraulic Fowler flaps (`T.O. 01-75F-1`).
    ToggleTypeSwitch,
    /// `I`: cycle radiator coolant flaps & oil cooler shutters (`20%` → `60%` → `100%` → `0%`).
    CycleCoolingFlaps,
    /// `Z`: feather or unfeather the outermost port propeller (`85°` edge-on).
    ToggleFeatherLeft,
    /// `X`: feather or unfeather the outermost starboard propeller (`85°` edge-on).
    ToggleFeatherRight,
    /// `,`: bug HSI heading `5°` left.
    HeadingBugLeft,
    /// `.`: bug HSI heading `5°` right.
    HeadingBugRight,
    /// `/`: sync HSI heading bug to current heading.
    SyncHeadingBug,
    /// `-`: decrease altimeter baro QNH by `1 hPa`.
    BaroDown,
    /// `=`: increase altimeter baro QNH by `1 hPa`.
    BaroUp,
    /// `\`: reset altimeter baro QNH to standard `1013.25 hPa`.
    BaroStd,
    /// `;`: cycle weather presets (`Clear ISA` → `Fair Cumulus` → ... → `Thunderstorm`).
    CycleWeatherPreset,
    /// `'`: synchronize barometric altimeter setting to local sea-level QNH.
    SyncBaroQnh,
    /// `` ` ``: toggle all aircraft anti-ice systems (pitot heat, carb heat, de-ice).
    ToggleAntiIce,
    /// `9`: toggle EFB lateral/vertical autopilot guidance (`AP NAV` / `AP OFF`).
    ToggleAutopilot,
    /// `Enter`: press cockpit COM1 PTT once for FAA AIM 2-1-8 Pilot-Controlled Lighting.
    KeyCom1Ptt,
}

/// What a number key picks: a scripted scenario (`1`–`8`), or `None` (`0`) for free flight.
pub fn scenario_key(event: &KeyEvent) -> Option<Option<ScenarioProfile>> {
    if event.state != ElementState::Pressed || event.repeat {
        return None;
    }
    let PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    let digit = match code {
        KeyCode::Digit0 => return Some(None),
        KeyCode::Digit1 => 1,
        KeyCode::Digit2 => 2,
        KeyCode::Digit3 => 3,
        KeyCode::Digit4 => 4,
        KeyCode::Digit5 => 5,
        KeyCode::Digit6 => 6,
        KeyCode::Digit7 => 7,
        KeyCode::Digit8 => 8,
        _ => return None,
    };
    ScenarioProfile::from_digit(digit).map(Some)
}

/// Maps a key press to an action. Only rotary controls auto-repeat.
pub fn cockpit_action(event: &KeyEvent) -> Option<CockpitAction> {
    if event.state != ElementState::Pressed {
        return None;
    }
    let PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    if let Some(command) = radio_key(code, event.repeat) {
        return Some(CockpitAction::Radio(command));
    }
    if event.repeat {
        return None;
    }
    match code {
        KeyCode::Tab => Some(CockpitAction::CycleViewport),
        KeyCode::KeyC => Some(CockpitAction::CycleVirtualCamera),
        KeyCode::KeyK => Some(CockpitAction::CycleAirport),
        KeyCode::KeyV => Some(CockpitAction::CycleVehicle),
        KeyCode::KeyH => Some(CockpitAction::ToggleInstruments),
        KeyCode::F6 => Some(CockpitAction::TogglePfd),
        KeyCode::F7 => Some(CockpitAction::ToggleHsi),
        KeyCode::F8 => Some(CockpitAction::ToggleCockpitInterior),
        KeyCode::KeyU => Some(CockpitAction::ToggleHud),
        KeyCode::KeyP => Some(CockpitAction::CycleAvionicsPreset),
        KeyCode::Space => Some(CockpitAction::TogglePause),
        KeyCode::BracketRight => Some(CockpitAction::CycleWarp),
        KeyCode::KeyL => Some(CockpitAction::CycleSkyTime),
        KeyCode::KeyF => Some(CockpitAction::FlapsDown),
        KeyCode::KeyG => Some(CockpitAction::FlapsUp),
        KeyCode::KeyY | KeyCode::BracketLeft => Some(CockpitAction::ToggleGear),
        KeyCode::KeyO => Some(CockpitAction::ToggleLandingLight),
        KeyCode::KeyM => Some(CockpitAction::CycleMagnetos),
        KeyCode::KeyR => Some(CockpitAction::MixtureRich),
        KeyCode::KeyT => Some(CockpitAction::MixtureLean),
        KeyCode::KeyN => Some(CockpitAction::CycleSensorRealism),
        KeyCode::KeyJ => Some(CockpitAction::ToggleEfb),
        KeyCode::KeyQ => Some(CockpitAction::ToggleTypeSwitch),
        KeyCode::KeyI => Some(CockpitAction::CycleCoolingFlaps),
        KeyCode::KeyZ => Some(CockpitAction::ToggleFeatherLeft),
        KeyCode::KeyX => Some(CockpitAction::ToggleFeatherRight),
        KeyCode::Comma => Some(CockpitAction::HeadingBugLeft),
        KeyCode::Period => Some(CockpitAction::HeadingBugRight),
        KeyCode::Slash => Some(CockpitAction::SyncHeadingBug),
        KeyCode::Minus => Some(CockpitAction::BaroDown),
        KeyCode::Equal => Some(CockpitAction::BaroUp),
        KeyCode::Backslash => Some(CockpitAction::BaroStd),
        KeyCode::Semicolon => Some(CockpitAction::CycleWeatherPreset),
        KeyCode::Quote => Some(CockpitAction::SyncBaroQnh),
        KeyCode::Backquote => Some(CockpitAction::ToggleAntiIce),
        KeyCode::Digit9 => Some(CockpitAction::ToggleAutopilot),
        KeyCode::Enter => Some(CockpitAction::KeyCom1Ptt),
        _ => None,
    }
}

fn radio_key(code: KeyCode, repeat: bool) -> Option<crate::host_guidance::radio::Command> {
    use crate::host_guidance::radio::Command;
    Some(match code {
        KeyCode::F1 => Command::Tune(-20),
        KeyCode::F2 => Command::Tune(20),
        KeyCode::F3 => Command::Course(-10),
        KeyCode::F4 => Command::Course(10),
        KeyCode::PageDown => Command::Tune(-1),
        KeyCode::PageUp => Command::Tune(1),
        KeyCode::Home => Command::Course(-1),
        KeyCode::End => Command::Course(1),
        _ if repeat => return None,
        KeyCode::F5 => Command::Training,
        KeyCode::F9 => Command::Select,
        KeyCode::F10 => Command::Vor,
        KeyCode::F11 => Command::Loc,
        KeyCode::F12 => Command::Direct,
        _ => return None,
    })
}

/// Applies discrete aircraft [`SystemControls`](sim_core::SystemControls) actions to `flight`.
pub fn apply_aircraft_system_action(action: CockpitAction, flight: &mut Flight) {
    let engines = flight.articulation().gauges.engine_count;
    let damped = flight.free_vehicle() == Some(FreeFlightVehicle::JsbsimWp3d);
    flight.update_system_controls(|sys| match action {
        CockpitAction::FlapsDown => sys.flaps_norm = (sys.flaps_norm + FLAP_STEP).clamp(0.0, 1.0),
        CockpitAction::FlapsUp => sys.flaps_norm = (sys.flaps_norm - FLAP_STEP).clamp(0.0, 1.0),
        CockpitAction::ToggleGear => sys.gear_down = !sys.gear_down,
        CockpitAction::ToggleLandingLight => sys.landing_light = !sys.landing_light,
        CockpitAction::CycleMagnetos => {
            sys.magnetos = match sys.magnetos {
                MagnetoSwitch::Both | MagnetoSwitch::Start => MagnetoSwitch::Left,
                MagnetoSwitch::Left => MagnetoSwitch::Right,
                MagnetoSwitch::Right => MagnetoSwitch::Off,
                MagnetoSwitch::Off => MagnetoSwitch::Both,
            };
        }
        CockpitAction::MixtureRich => {
            sys.mixture_norm = (sys.mixture_norm + MIXTURE_STEP).clamp(0.0, 1.0);
            sys.fuel_cutoff = false;
        }
        CockpitAction::MixtureLean => {
            sys.mixture_norm = (sys.mixture_norm - MIXTURE_STEP).clamp(0.0, 1.0);
        }
        CockpitAction::ToggleTypeSwitch if damped => sys.yaw_damper = !sys.yaw_damper,
        CockpitAction::ToggleTypeSwitch => sys.flap_valve_closed = !sys.flap_valve_closed,
        CockpitAction::CycleCoolingFlaps => {
            let [cur, _] = sys.coolant_flap_norm;
            let next = if cur < 0.10 {
                0.20
            } else if cur < 0.40 {
                0.60
            } else if cur < 0.85 {
                1.00
            } else {
                0.0
            };
            sys.coolant_flap_norm = [next; 2];
            sys.oil_shutter_norm = [next; 2];
        }
        CockpitAction::ToggleFeatherLeft => sys.toggle_outer_feather(false, engines),
        CockpitAction::ToggleFeatherRight => sys.toggle_outer_feather(true, engines),
        CockpitAction::Radio(_)
        | CockpitAction::CycleViewport
        | CockpitAction::CycleVirtualCamera
        | CockpitAction::CycleAirport
        | CockpitAction::CycleVehicle
        | CockpitAction::ToggleInstruments
        | CockpitAction::TogglePfd
        | CockpitAction::ToggleHsi
        | CockpitAction::ToggleCockpitInterior
        | CockpitAction::ToggleHud
        | CockpitAction::CycleAvionicsPreset
        | CockpitAction::TogglePause
        | CockpitAction::CycleWarp
        | CockpitAction::CycleSkyTime
        | CockpitAction::CycleSensorRealism
        | CockpitAction::ToggleEfb
        | CockpitAction::HeadingBugLeft
        | CockpitAction::HeadingBugRight
        | CockpitAction::SyncHeadingBug
        | CockpitAction::BaroDown
        | CockpitAction::BaroUp
        | CockpitAction::BaroStd
        | CockpitAction::CycleWeatherPreset
        | CockpitAction::SyncBaroQnh
        | CockpitAction::ToggleAntiIce
        | CockpitAction::ToggleAutopilot
        | CockpitAction::KeyCom1Ptt => {}
    });
}

/// Flight keys (rebindable through [`KeyBindings`]; by default the arrows fly with Down as
/// stick back, A/D are rudder, W/S move the throttle, B holds wheel brakes, and E holds the
/// engine starter). The keyboard writes a stick axis only when one of its keys changes, so
/// it never zeroes a gamepad or yoke that is also connected.
#[derive(Debug, Default)]
pub struct Keyboard {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    rudder_left: bool,
    rudder_right: bool,
    throttle_up: bool,
    throttle_down: bool,
    brakes_held: bool,
    starter_held: bool,
}

impl Keyboard {
    /// Records a key change and updates the stick axes or momentary aircraft switches it
    /// affects; returns whether `event` was a flight key.
    pub fn handle(
        &mut self,
        event: &KeyEvent,
        shift: bool,
        keys: &KeyBindings,
        mapper: &mut InputMapper,
        flight: &mut Flight,
    ) -> bool {
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        let Some(action) = keys.action_for(code) else {
            return auxiliary::key(
                flight,
                code,
                shift,
                event.state == ElementState::Pressed,
                event.repeat,
            );
        };
        let pressed = event.state == ElementState::Pressed;
        match action {
            KeyAction::Brakes => {
                if self.brakes_held != pressed {
                    self.brakes_held = pressed;
                    flight.update_system_controls(|sys| {
                        sys.wheel_brake_norm = if pressed { 1.0 } else { 0.0 };
                    });
                }
                return true;
            }
            KeyAction::Starter => {
                if self.starter_held != pressed {
                    self.starter_held = pressed;
                    flight.update_system_controls(|sys| sys.starter = pressed);
                }
                return true;
            }
            _ => {}
        }
        let (flag, control) = match action {
            KeyAction::RollLeft => (&mut self.left, Some(Control::Roll)),
            KeyAction::RollRight => (&mut self.right, Some(Control::Roll)),
            KeyAction::PitchDown => (&mut self.up, Some(Control::Pitch)),
            KeyAction::PitchUp => (&mut self.down, Some(Control::Pitch)),
            KeyAction::YawLeft => (&mut self.rudder_left, Some(Control::Yaw)),
            KeyAction::YawRight => (&mut self.rudder_right, Some(Control::Yaw)),
            KeyAction::ThrottleUp => (&mut self.throttle_up, None),
            KeyAction::ThrottleDown | KeyAction::Brakes | KeyAction::Starter => {
                (&mut self.throttle_down, None)
            }
        };
        if *flag == pressed {
            return true;
        }
        *flag = pressed;
        match control {
            Some(Control::Roll) => mapper.set(Control::Roll, axis(self.right, self.left)),
            Some(Control::Pitch) => mapper.set(Control::Pitch, axis(self.down, self.up)),
            Some(Control::Yaw) => {
                mapper.set(Control::Yaw, axis(self.rudder_right, self.rudder_left));
            }
            Some(Control::Throttle) | None => {}
        }
        true
    }

    /// Whether any flight key is held.
    #[must_use]
    pub const fn any_held(&self) -> bool {
        self.left
            || self.right
            || self.up
            || self.down
            || self.rudder_left
            || self.rudder_right
            || self.throttle_up
            || self.throttle_down
    }

    /// Lets go of every held key, centring the stick axes the keyboard was holding off-centre
    /// and releasing brakes and starter, so nothing stays held while the `Esc` menu has the
    /// keyboard.
    pub fn release_all(&mut self, mapper: &mut InputMapper, flight: &mut Flight) {
        if self.left || self.right {
            mapper.set(Control::Roll, 0.0);
        }
        if self.up || self.down {
            mapper.set(Control::Pitch, 0.0);
        }
        if self.rudder_left || self.rudder_right {
            mapper.set(Control::Yaw, 0.0);
        }
        if self.brakes_held || self.starter_held {
            let brakes = self.brakes_held;
            let starter = self.starter_held;
            flight.update_system_controls(|sys| {
                if brakes {
                    sys.wheel_brake_norm = 0.0;
                }
                if starter {
                    sys.starter = false;
                }
            });
        }
        auxiliary::release(flight);
        flight.take_hands_off();
        *self = Self::default();
    }

    /// Moves the throttle while its keys are held.
    pub fn update(&self, elapsed_s: f64, mapper: &mut InputMapper) {
        let direction = axis(self.throttle_up, self.throttle_down);
        if direction != 0.0 {
            let throttle = mapper.controls().throttle + direction * THROTTLE_RATE_PER_S * elapsed_s;
            mapper.set(Control::Throttle, throttle);
        }
    }
}

fn axis(positive: bool, negative: bool) -> f64 {
    f64::from(u8::from(positive)) - f64::from(u8::from(negative))
}

#[test]
fn only_incremental_radio_controls_repeat() {
    use crate::host_guidance::radio::Command;
    for (key, action) in [
        (KeyCode::F5, Command::Training),
        (KeyCode::F9, Command::Select),
        (KeyCode::F10, Command::Vor),
        (KeyCode::F11, Command::Loc),
        (KeyCode::F12, Command::Direct),
    ] {
        assert_eq!(radio_key(key, false), Some(action));
        assert_eq!(radio_key(key, true), None);
    }
    for (key, steps) in [
        (KeyCode::F1, -20),
        (KeyCode::F2, 20),
        (KeyCode::PageDown, -1),
        (KeyCode::PageUp, 1),
    ] {
        assert_eq!(radio_key(key, true), Some(Command::Tune(steps)));
    }
    assert_eq!(radio_key(KeyCode::F4, true), Some(Command::Course(10)));
    assert_eq!(radio_key(KeyCode::Home, true), Some(Command::Course(-1)));
    assert_eq!(radio_key(KeyCode::F8, false), None);
}
