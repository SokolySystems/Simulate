//! Parametric `HST` (`NORAD 20580`) servicer verification vehicle and chemical vs.
//! electric propulsion trade study built on continuous 6-DoF `DOP853` orbital mechanics.

mod high_thrust;
mod low_thrust;
mod physics;
mod spec;
mod sweep;
mod vehicle_model;

pub use physics::{
    LowThrustStationProbe, ServicerEvaluationReport, ServicerMissionConstraints, TransferRegime,
    evaluate_hst_servicer,
};
pub use spec::{
    EclipseThrustPolicy, ParametricServicerSpec, PropulsionKind, default_servicer_candidates,
};
pub use sweep::{TradeStudyReport, run_hst_servicer_trade_study, sweep_servicer_parameters};
