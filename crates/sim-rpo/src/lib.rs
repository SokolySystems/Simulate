//! Reusable autonomous rendezvous and docking (`AR&D`) guidance, safety-corridor
//! control laws, and OpenUSD docking port generators (`54" LIDS` and `APAS-95`).

mod controller;
mod cw;
mod error;
mod lvlh;
mod ports;
mod state_machine;

pub use controller::{
    RpoActuatorConfig, RpoDockingController, RpoStepOutput, RpoStepTelemetry, TargetOrbitReference,
};
pub use cw::{cw_state_transition_pos_vel, cw_two_impulse_transfer};
pub use error::RpoError;
pub use lvlh::{LvlhState, icrf_to_lvlh_frame, icrf_to_lvlh_relative, lvlh_to_icrf_relative};
pub use ports::{
    DockingPortEnvelope, DockingPortKind, DockingPortMount, PortContactCheck, generate_apas95_usda,
    generate_cdt_standoff_target_usda, generate_lids54_active_usda,
    generate_lids54_passive_scm_usda,
};
pub use state_machine::{RpoControlMode, RpoPhase, RpoSafetyConfig};
