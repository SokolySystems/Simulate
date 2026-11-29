//! Parametric `HST` (`NORAD 20580`) servicer verification vehicle, real COTS propulsion
//! & 28.5-degree rideshare trade study, live eclipse/PV budget solver, and continuous
//! 6-DoF `DOP853` orbital mechanics.

mod cots;
mod high_thrust;
mod low_thrust;
mod physics;
mod solar_power;
mod spec;
mod sweep;
mod vehicle_model;

pub use cots::{
    ChemicalKickSpec, CostBreakdown, CotsEngineSpec, PropellantToxicity, RideshareCostModel,
    RideshareTier, cots_engine_catalog, find_cots_engine,
};
pub use physics::{
    LowThrustStationProbe, ServicerEvaluationReport, ServicerMissionConstraints, TransferRegime,
    evaluate_hst_servicer,
};
pub use solar_power::{
    MissionProfileMode, SolarArrayPointing, SolarPowerBudget, cots_rideshare_candidates,
    evaluate_solar_power_budget,
};
pub use spec::{
    EclipseThrustPolicy, ParametricServicerSpec, PropulsionKind, default_servicer_candidates,
};
pub use sweep::{
    PvPowerFeasibilityPoint, PvPowerFeasibilityRegion, TradeStudyReport,
    map_pv_power_feasibility_region, run_hst_servicer_trade_study, sweep_servicer_parameters,
};
