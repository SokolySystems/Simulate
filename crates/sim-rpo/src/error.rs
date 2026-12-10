//! Error types for autonomous rendezvous, proximity operations, and docking (`RPO`).

use thiserror::Error;

/// Errors returned by LVLH frame conversions, Clohessy–Wiltshire targeting,
/// docking port envelope checks, and RPO guidance evaluation.
#[derive(Clone, Debug, PartialEq, Error)]
pub enum RpoError {
    /// Non-finite position, velocity, mass, or configuration input.
    #[error("non-finite input encountered in RPO calculation")]
    NonFiniteInput,
    /// Target orbital state has degenerate radius or angular momentum for LVLH triad construction.
    #[error("degenerate target orbital state for LVLH frame construction")]
    InvalidOrbitalState,
    /// Clohessy–Wiltshire transfer time of flight or mean motion is non-positive or non-finite.
    #[error("invalid CW time of flight ({tof_s} s) or mean motion ({mean_motion_rad_s} rad/s)")]
    InvalidTransferParameters {
        /// Requested transfer duration (`s`).
        tof_s: f64,
        /// Target orbital mean motion (`rad/s`).
        mean_motion_rad_s: f64,
    },
    /// Clohessy–Wiltshire position-to-velocity submatrix $\Phi_{rv}$ is singular at `tof_s`.
    #[error("Clohessy-Wiltshire transfer matrix is singular at tof = {tof_s} s")]
    SingularTransferMatrix {
        /// Transfer duration where $\Phi_{rv}$ became ill-conditioned (`s`).
        tof_s: f64,
    },
    /// Port envelope parameters violate physical ordering or positivity constraints.
    #[error("invalid docking port envelope: {detail}")]
    InvalidPortEnvelope {
        /// Description of the invalid parameter.
        detail: String,
    },
    /// Safety corridor or controller configuration is physically invalid.
    #[error("invalid RPO safety/controller configuration: {detail}")]
    InvalidSafetyConfig {
        /// Description of the invalid parameter.
        detail: String,
    },
    /// Underlying `sim_orbital` docking gate rejected the capture geometry or rates.
    #[error("orbital docking gate rejected capture: {0}")]
    DockingGateRejected(#[from] sim_orbital::DockingError),
    /// Compliant LIDS/SCM docking simulation error.
    #[error("compliant docking simulation error: {0}")]
    DockingSimulation(String),
    /// Multibody solver or model assembly error.
    #[error("multibody error: {0}")]
    Multibody(String),
}

impl From<mbd_multibody::MultibodyError> for RpoError {
    fn from(err: mbd_multibody::MultibodyError) -> Self {
        Self::Multibody(err.to_string())
    }
}
