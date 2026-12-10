//! Reusable autonomous rendezvous and docking (`AR&D`) LVLH/CW guidance,
//! compliant 3-body `54" LIDS` / `SCM` docking contact dynamics, 6-axis RCS
//! authority and plume heating, dual-spacecraft SADA tracking, and OpenUSD
//! docking port generators (`54" LIDS` and `APAS-95`).

mod controller;
mod cw;
pub mod docking;
mod error;
pub mod lids_scm;
mod lvlh;
pub mod plume;
mod ports;
pub mod rcs;
pub mod sada;
mod scenarios;
mod state_machine;
mod tumbling;

pub use controller::{
    RpoActuatorConfig, RpoDockingController, RpoStepOutput, RpoStepTelemetry, TargetOrbitReference,
};
pub use cw::{cw_state_transition_pos_vel, cw_two_impulse_transfer};
pub use error::RpoError;
pub use lvlh::{LvlhState, icrf_to_lvlh_frame, icrf_to_lvlh_relative, lvlh_to_icrf_relative};
pub use ports::{
    DockingPortEnvelope, DockingPortKind, DockingPortMount, PortContactCheck,
    generate_apas95_articulated_usda, generate_apas95_usda, generate_cdt_standoff_target_usda,
    generate_lids54_active_articulated_usda, generate_lids54_active_usda,
    generate_lids54_passive_scm_usda,
};
pub use scenarios::{RpoScenarioKind, RpoScenarioResult, RpoScenarioSample, run_rpo_scenario};
pub use state_machine::{RpoControlMode, RpoPhase, RpoSafetyConfig};
pub use tumbling::{
    ForcedMotionInput, ForcedMotionOutput, PostCaptureDetumbleConfig, PostCaptureDetumbleReport,
    PostCaptureDetumbleSample, compute_forced_motion_kinematics,
    compute_post_capture_detumble_torque, propagate_torque_free_attitude_rk4,
    simulate_post_capture_detumble, sweeping_tumble_escape_direction, torque_free_omega_dot,
};
