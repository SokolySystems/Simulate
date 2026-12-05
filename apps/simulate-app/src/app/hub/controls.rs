//! Control-rebinding and preset hub helpers for [`FlightApp`].

use tracing::info;

use super::FlightApp;
use crate::controls::{CONTROLS, CaptureTarget, ControlScheme, KeyAction, key_label};
use crate::esc_menu::{ControlsStatus, MenuCommand, Step};

pub(super) fn controls_status(scheme: &ControlScheme) -> ControlsStatus {
    ControlsStatus {
        preset: scheme.preset(),
        automatic: scheme.is_automatic(),
        rows: scheme.axis_rows(),
        keys: KeyAction::ALL
            .into_iter()
            .map(|action| (action, key_label(scheme.keys().key_for(action))))
            .collect(),
        capture: scheme.capture(),
        live: scheme.live(),
        source: scheme.source(),
        controller: scheme.controller().map(str::to_owned),
    }
}

impl FlightApp {
    pub(super) fn apply_control_command(&mut self, command: MenuCommand) {
        let forward = |step: Step| step == Step::Next;
        match command {
            MenuCommand::Preset(step) => {
                let preset = self.controls.step_preset(forward(step));
                info!(preset = preset.title(), "selected control preset");
            }
            MenuCommand::PresetAuto => self.controls.reset_automatic(),
            MenuCommand::RebindAxis(control) => {
                self.controls.begin_capture(CaptureTarget::Axis(control))
            }
            MenuCommand::InvertAxis(control) => self.controls.toggle_invert(control),
            MenuCommand::Deadzone(control, step) => {
                self.controls.step_deadzone(control, forward(step))
            }
            MenuCommand::Expo(control, step) => self.controls.step_expo(control, forward(step)),
            MenuCommand::RebindKey(action) => {
                self.controls.begin_capture(CaptureTarget::Key(action))
            }
            _ => {}
        }
        debug_assert!(CONTROLS.len() == 4);
    }
}
