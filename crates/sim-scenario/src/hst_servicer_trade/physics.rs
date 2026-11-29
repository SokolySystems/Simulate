//! Mission evaluation, end-of-life mode bookkeeping, COTS cost integration, and
//! feasibility breakdown for the `HST` parametric servicer trade study.

use sim_geo::BodyEllipsoid;
use sim_hst::{HST_MASS_KG, hst_gp_epoch, hst_initial_plant_state, hst_orbit_summary};
use sim_orbital::{BuiltinSolarSystem2026_2028, ForceModel};

use crate::ScenarioError;

use super::{
    cots::{CostBreakdown, PropellantToxicity, RideshareCostModel, RideshareTier},
    high_thrust::execute_high_thrust_reboost,
    low_thrust::execute_low_thrust_reboost,
    solar_power::{MissionProfileMode, SolarPowerBudget, evaluate_solar_power_budget},
    spec::ParametricServicerSpec,
    vehicle_model::{
        PropellantBookkeeping, compute_propellant_bookkeeping, ideal_hohmann_dv_m_s,
        rdv_exhaust_vel,
    },
};

pub(super) const EARTH_MU_M3_S2: f64 = BodyEllipsoid::WGS84.mu_m3_s2;
pub(super) const EARTH_EQ_RADIUS_M: f64 = BodyEllipsoid::WGS84.semi_major_m;
pub(super) const HIGH_THRUST_ACCEL_THRESHOLD_M_S2: f64 = 0.005;
pub(super) const MIN_THRUST_TO_DRAG_RATIO: f64 = 1.25;
pub(super) const MIN_TARGETED_DEORBIT_THRUST_N: f64 = 120.0;
pub(super) const SECONDS_PER_DAY: f64 = 86_400.0;

/// Mission-level constraints and evaluation toggles for `HST` reboost trade studies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServicerMissionConstraints {
    /// Target circularized reboost altitude above WGS84 equatorial radius (`m`, default `600_000.0`).
    pub target_altitude_m: f64,
    /// Structural proper acceleration cap while mated to `HST` (`m/s^2`, default `0.25`).
    pub max_docked_accel_m_s2: f64,
    /// Maximum allowable operational reboost duration (`days`, default `90.0`).
    pub max_reboost_days: f64,
    /// Number of additional reboost cycles beyond the initial `468.5 -> 600 km` raise (`0` = single).
    pub extra_reboost_cycles: u32,
    /// Run a continuous 3-orbit `DOP853` finite-mass spiral verification on feasible low-thrust cases.
    pub verify_multi_orbit_spiral: bool,
    /// Post-reboost end-of-life mission strategy (`DetachAndSelfDeorbit` by default).
    pub mission_mode: MissionProfileMode,
    /// Post-reboost attached support duration (`years`, default `5.0`).
    pub post_reboost_years: f64,
    /// Reject toxic hypergolic propellants under strict non-toxic rideshare port rules.
    pub strict_non_toxic_rideshare: bool,
    /// Optional launch wet-mass ceiling (`kg`, e.g. `Some(320.0)` or `Some(830.0)`).
    pub max_launch_wet_mass_kg: Option<f64>,
}

impl Default for ServicerMissionConstraints {
    fn default() -> Self {
        Self {
            target_altitude_m: 600_000.0,
            max_docked_accel_m_s2: 0.25,
            max_reboost_days: 90.0,
            extra_reboost_cycles: 0,
            verify_multi_orbit_spiral: true,
            mission_mode: MissionProfileMode::DetachAndSelfDeorbit,
            post_reboost_years: 5.0,
            strict_non_toxic_rideshare: false,
            max_launch_wet_mass_kg: None,
        }
    }
}

impl ServicerMissionConstraints {
    /// Validates mission constraint bounds.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        if !self.target_altitude_m.is_finite() || self.target_altitude_m < 480_000.0 {
            return Err(mission_err(
                "target_altitude_m must be finite and >= 480 km",
            ));
        }
        if !self.max_docked_accel_m_s2.is_finite() || self.max_docked_accel_m_s2 <= 0.0 {
            return Err(mission_err(
                "max_docked_accel_m_s2 must be finite and positive",
            ));
        }
        if !self.max_reboost_days.is_finite() || self.max_reboost_days <= 0.0 {
            return Err(mission_err("max_reboost_days must be finite and positive"));
        }
        if !self.post_reboost_years.is_finite() || self.post_reboost_years < 0.0 {
            return Err(mission_err("post_reboost_years must be finite and >= 0"));
        }
        if let Some(cap) = self.max_launch_wet_mass_kg
            && (!cap.is_finite() || cap <= 0.0)
        {
            return Err(mission_err(
                "max_launch_wet_mass_kg must be finite and positive",
            ));
        }
        Ok(())
    }
}

/// Which orbital transfer physics branch evaluated the candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferRegime {
    /// Two-burn finite-thrust Hohmann transfer (`a_stack >= 0.005 m/s^2`).
    HighThrustHohmann,
    /// Eclipse-gated continuous low-thrust spiral (`a_stack < 0.005 m/s^2`).
    LowThrustSpiral,
}

/// Telemetry extracted from a single full-orbit `DOP853` low-thrust physics station.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LowThrustStationProbe {
    /// Station circular reference altitude (`m`).
    pub station_altitude_m: f64,
    /// Orbit-averaged visible solar fraction (`[0.0, 1.0]`).
    pub sunlit_duty_frac: f64,
    /// Orbit-averaged effective thrust throttle fraction (`[0.0, 1.0]`).
    pub effective_thrust_duty_frac: f64,
    /// Orbit-averaged `NRLMSISE-00` aerodynamic drag force (`N`).
    pub avg_drag_n: f64,
    /// Ratio of orbit-averaged effective thrust to orbit-averaged drag (`dimensionless`).
    pub thrust_to_drag_ratio: f64,
    /// Net semi-major axis change over one full orbit (`m`).
    pub delta_a_per_orbit_m: f64,
    /// Net secular altitude climb rate $\dot{a}_{\text{net}}$ (`m/day`).
    pub net_climb_rate_m_day: f64,
    /// Eccentricity change over one full orbit.
    pub delta_e_per_orbit: f64,
    /// Propellant consumed over one full orbit (`kg`).
    pub prop_burned_per_orbit_kg: f64,
}

/// Full physics evaluation and feasibility breakdown for one [`ParametricServicerSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct ServicerEvaluationReport {
    /// Input servicer specification.
    pub spec: ParametricServicerSpec,
    /// Mission profile mode evaluated.
    pub mission_mode: MissionProfileMode,
    /// Transfer regime selected from docked acceleration.
    pub branch: TransferRegime,
    /// `true` iff all physics, timeline, deorbit thrust, rideshare, and propellant gates pass.
    pub feasible: bool,
    /// Diagnostic reasons when `feasible == false`.
    pub infeasibility_reasons: Vec<String>,
    /// `DOP853` mass-conservation audit flag (must remain `false`).
    pub mass_conservation_exempt: bool,
    /// Candidate launch wet mass (`dry + total propellant capacity`, `kg`).
    pub launch_wet_mass_kg: f64,
    /// Candidate dry mass (`bus + propulsion/EPS`, `kg`).
    pub total_dry_mass_kg: f64,
    /// Exact backward-rocket-equation minimum wet mass required for this mission (`kg`).
    pub minimum_mission_wet_mass_kg: f64,
    /// Propellant burned during solo phasing and rendezvous before mating (`kg`).
    pub rendezvous_propellant_kg: f64,
    /// Propellant burned during coupled `HST` reboost cycle(s) (`kg`).
    pub coupled_reboost_propellant_kg: f64,
    /// Post-reboost coupled station-keeping $\Delta v$ (`m/s`).
    pub station_keeping_dv_m_s: f64,
    /// Propellant burned during post-reboost station-keeping (`kg`).
    pub station_keeping_propellant_kg: f64,
    /// Propellant required for post-mission solo or coupled controlled disposal (`kg`).
    pub disposal_propellant_kg: f64,
    /// Total mission propellant required (`kg`).
    pub required_propellant_kg: f64,
    /// Unused propellant margin (`total_capacity - required_propellant_kg`, `kg`).
    pub propellant_margin_kg: f64,
    /// Final-stage thrust available for targeted controlled deorbit (`N`).
    pub deorbit_burn_thrust_n: f64,
    /// Ideal two-body impulsive Hohmann $\Delta v$ for one reboost (`m/s`).
    pub ideal_impulsive_dv_m_s: f64,
    /// Actual coupled reboost thrust $\Delta v$ across all cycles (`m/s`).
    pub actual_coupled_dv_m_s: f64,
    /// Burn 1 $\Delta v$ for high-thrust transfers (`m/s`, `0` for low-thrust spirals).
    pub burn1_dv_m_s: f64,
    /// Burn 2 $\Delta v$ for high-thrust transfers (`m/s`, `0` for low-thrust spirals).
    pub burn2_dv_m_s: f64,
    /// Finite-burn gravity/steering loss (`actual - ideal - drag_loss`, `m/s`, single cycle).
    pub gravity_loss_m_s: f64,
    /// Integrated atmospheric drag $\Delta v$ loss across all reboost cycles (`m/s`).
    pub drag_loss_m_s: f64,
    /// Total coupled reboost transfer duration across all cycles (`days`).
    pub transfer_days: f64,
    /// Peak proper acceleration observed during mated flight (`m/s^2`).
    pub peak_docked_accel_m_s2: f64,
    /// Orbit-averaged sunlit fraction (`1.0` for high-thrust continuous burns).
    pub avg_sunlit_duty_frac: f64,
    /// Orbit-averaged aerodynamic drag force on the mated stack (`N`).
    pub avg_drag_n: f64,
    /// Effective thrust-to-drag ratio (`avg_effective_thrust / avg_drag`).
    pub thrust_to_drag_ratio: f64,
    /// Post-reboost perigee altitude above WGS84 equatorial radius (`m`).
    pub final_perigee_altitude_m: f64,
    /// Post-reboost apogee altitude above WGS84 equatorial radius (`m`).
    pub final_apogee_altitude_m: f64,
    /// Post-reboost mean altitude $a - R_{\text{eq}}$ (`m`).
    pub final_mean_altitude_m: f64,
    /// Post-reboost orbital eccentricity.
    pub final_eccentricity: f64,
    /// Observed semi-major axis gain from the 3-orbit continuous `DOP853` spiral check (`m`).
    pub spiral_3orbit_da_m: Option<f64>,
    /// Observed propellant consumed during the 3-orbit continuous `DOP853` spiral check (`kg`).
    pub spiral_3orbit_dm_kg: Option<f64>,
    /// Per-station 1-orbit `DOP853` probes for low-thrust electric transfers.
    pub station_probes: Vec<LowThrustStationProbe>,
    /// Combined propellant toxicity classification.
    pub toxicity: PropellantToxicity,
    /// Classified 28.5-degree rideshare port tier.
    pub rideshare_tier: RideshareTier,
    /// Nominal and worst-case $J_2$ $\beta$-angle photovoltaic + battery power budget.
    pub solar_power_budget: SolarPowerBudget,
    /// Launch, range-safety, hardware, propellant, and active ops ROM breakdown (`$M`).
    pub cost_breakdown: CostBreakdown,
}

/// Evaluates a single [`ParametricServicerSpec`] against [`ServicerMissionConstraints`].
pub fn evaluate_hst_servicer(
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
) -> Result<ServicerEvaluationReport, ScenarioError> {
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    evaluate_with_solar(spec, constraints, &solar, &force_model)
}

pub(super) fn evaluate_with_solar(
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
) -> Result<ServicerEvaluationReport, ScenarioError> {
    spec.validate()?;
    constraints.validate()?;

    let t0 = hst_gp_epoch()?;
    let initial_hst = hst_initial_plant_state();
    let init_orbit = hst_orbit_summary(&initial_hst);
    let ideal_dv_1 =
        ideal_hohmann_dv_m_s(init_orbit.mean_altitude_m, constraints.target_altitude_m);
    let power_budget =
        evaluate_solar_power_budget(spec, constraints.target_altitude_m, solar, force_model)?;

    let v_e_rdv = rdv_exhaust_vel(spec);
    let launch_wet = spec.launch_wet_mass_kg();
    let rdv_prop = launch_wet * (1.0 - libm::exp(-spec.solo_rendezvous_dv_m_s / v_e_rdv));
    let prop_at_mate = (spec.total_propellant_capacity_kg() - rdv_prop).max(0.0);
    let composite_mate_mass = HST_MASS_KG + spec.total_dry_mass_kg() + prop_at_mate;
    let a_stack = spec.nominal_thrust_n / composite_mate_mass;
    let cycles = f64::from(1_u32.saturating_add(constraints.extra_reboost_cycles));

    let raw = if a_stack >= HIGH_THRUST_ACCEL_THRESHOLD_M_S2 {
        execute_high_thrust_reboost(
            solar,
            force_model,
            t0,
            &initial_hst,
            spec,
            constraints,
            prop_at_mate,
            ideal_dv_1,
        )?
    } else {
        execute_low_thrust_reboost(
            solar,
            force_model,
            t0,
            &initial_hst,
            spec,
            constraints,
            &power_budget,
            prop_at_mate,
            ideal_dv_1,
        )?
    };
    Ok(finalize_report(
        spec,
        constraints,
        power_budget,
        ideal_dv_1,
        cycles,
        raw,
    ))
}

pub(super) struct BranchMetrics {
    pub(super) branch: TransferRegime,
    pub(super) mass_conservation_exempt: bool,
    pub(super) single_cycle_coupled_dv_m_s: f64,
    pub(super) burn1_dv_m_s: f64,
    pub(super) burn2_dv_m_s: f64,
    pub(super) single_cycle_drag_loss_m_s: f64,
    pub(super) single_cycle_days: f64,
    pub(super) peak_docked_accel_m_s2: f64,
    pub(super) avg_sunlit_duty_frac: f64,
    pub(super) avg_drag_n: f64,
    pub(super) thrust_to_drag_ratio: f64,
    pub(super) final_perigee_altitude_m: f64,
    pub(super) final_apogee_altitude_m: f64,
    pub(super) final_mean_altitude_m: f64,
    pub(super) final_eccentricity: f64,
    pub(super) spiral_3orbit_da_m: Option<f64>,
    pub(super) spiral_3orbit_dm_kg: Option<f64>,
    pub(super) station_probes: Vec<LowThrustStationProbe>,
    pub(super) extra_infeasible_reason: Option<String>,
}

fn finalize_report(
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    power_budget: SolarPowerBudget,
    ideal_dv_1: f64,
    cycles: f64,
    raw: BranchMetrics,
) -> ServicerEvaluationReport {
    let total_coupled_dv = raw.single_cycle_coupled_dv_m_s * cycles;
    let total_drag_loss = raw.single_cycle_drag_loss_m_s * cycles;
    let total_days = raw.single_cycle_days * cycles;
    let bk = compute_propellant_bookkeeping(spec, constraints, total_coupled_dv);
    let cost_breakdown = RideshareCostModel::default().estimate_for_spec(
        spec,
        constraints.strict_non_toxic_rideshare,
        bk.primary_prop_req,
        bk.kick_prop_req,
        total_days,
    );
    let reasons =
        collect_infeasibility_reasons(spec, constraints, &bk, &cost_breakdown, total_days, &raw);
    let gravity_loss =
        (raw.single_cycle_coupled_dv_m_s - ideal_dv_1 - raw.single_cycle_drag_loss_m_s).max(0.0);

    ServicerEvaluationReport {
        spec: spec.clone(),
        mission_mode: constraints.mission_mode,
        branch: raw.branch,
        feasible: reasons.is_empty(),
        infeasibility_reasons: reasons,
        mass_conservation_exempt: raw.mass_conservation_exempt,
        launch_wet_mass_kg: spec.launch_wet_mass_kg(),
        total_dry_mass_kg: spec.total_dry_mass_kg(),
        minimum_mission_wet_mass_kg: bk.min_mission_wet_mass,
        rendezvous_propellant_kg: bk.rdv_prop,
        coupled_reboost_propellant_kg: bk.coupled_reboost_prop,
        station_keeping_dv_m_s: bk.sk_dv,
        station_keeping_propellant_kg: bk.sk_prop,
        disposal_propellant_kg: bk.disp_prop,
        required_propellant_kg: bk.required_prop,
        propellant_margin_kg: bk.margin_kg,
        deorbit_burn_thrust_n: spec.deorbit_burn_thrust_n(),
        ideal_impulsive_dv_m_s: ideal_dv_1,
        actual_coupled_dv_m_s: total_coupled_dv,
        burn1_dv_m_s: raw.burn1_dv_m_s,
        burn2_dv_m_s: raw.burn2_dv_m_s,
        gravity_loss_m_s: gravity_loss,
        drag_loss_m_s: total_drag_loss,
        transfer_days: total_days,
        peak_docked_accel_m_s2: raw.peak_docked_accel_m_s2,
        avg_sunlit_duty_frac: raw.avg_sunlit_duty_frac,
        avg_drag_n: raw.avg_drag_n,
        thrust_to_drag_ratio: raw.thrust_to_drag_ratio,
        final_perigee_altitude_m: raw.final_perigee_altitude_m,
        final_apogee_altitude_m: raw.final_apogee_altitude_m,
        final_mean_altitude_m: raw.final_mean_altitude_m,
        final_eccentricity: raw.final_eccentricity,
        spiral_3orbit_da_m: raw.spiral_3orbit_da_m,
        spiral_3orbit_dm_kg: raw.spiral_3orbit_dm_kg,
        station_probes: raw.station_probes,
        toxicity: spec.combined_toxicity(),
        rideshare_tier: cost_breakdown.rideshare_tier,
        solar_power_budget: power_budget,
        cost_breakdown,
    }
}

fn collect_infeasibility_reasons(
    spec: &ParametricServicerSpec,
    constraints: &ServicerMissionConstraints,
    bk: &PropellantBookkeeping,
    cost: &CostBreakdown,
    total_days: f64,
    raw: &BranchMetrics,
) -> Vec<String> {
    let mut reasons = Vec::new();
    if let Some(extra) = &raw.extra_infeasible_reason {
        reasons.push(extra.clone());
    }
    if total_days > constraints.max_reboost_days {
        reasons.push(format!(
            "transfer duration {:.2} d exceeds {:.1} d cap",
            total_days, constraints.max_reboost_days
        ));
    }
    if raw.thrust_to_drag_ratio < MIN_THRUST_TO_DRAG_RATIO {
        reasons.push(format!(
            "thrust-to-drag {:.2} < minimum {:.2}",
            raw.thrust_to_drag_ratio, MIN_THRUST_TO_DRAG_RATIO
        ));
    }
    if raw.peak_docked_accel_m_s2 > constraints.max_docked_accel_m_s2 + 1.0e-5 {
        reasons.push(format!(
            "peak docked accel {:.4} m/s^2 exceeds {:.4} m/s^2 limit",
            raw.peak_docked_accel_m_s2, constraints.max_docked_accel_m_s2
        ));
    }
    if bk.margin_kg < 0.0 {
        reasons.push(format!(
            "propellant deficit {:.1} kg (capacity {:.1} kg)",
            -bk.margin_kg,
            spec.total_propellant_capacity_kg()
        ));
    }
    if bk.is_bimodal && spec.propellant_capacity_kg < bk.primary_prop_req {
        reasons.push(format!(
            "EP Xenon deficit {:.1} kg (cap {:.1} kg)",
            bk.primary_prop_req - spec.propellant_capacity_kg,
            spec.propellant_capacity_kg
        ));
    }
    if bk.is_bimodal && spec.secondary_kick_propellant_kg < bk.kick_prop_req {
        reasons.push(format!(
            "chemical kick prop deficit {:.1} kg (cap {:.1} kg)",
            bk.kick_prop_req - spec.secondary_kick_propellant_kg,
            spec.secondary_kick_propellant_kg
        ));
    }
    if constraints.mission_mode == MissionProfileMode::StayAttachedWithControlledDeorbit
        && spec.deorbit_burn_thrust_n() < MIN_TARGETED_DEORBIT_THRUST_N
    {
        reasons.push(format!("final deorbit thrust {:.2} N < {:.1} N required for targeted controlled ocean splashdown", spec.deorbit_burn_thrust_n(), MIN_TARGETED_DEORBIT_THRUST_N));
    }
    if !cost.rideshare_compatible {
        reasons.push(
            "hypergolic toxic propellant rejected by strict non-toxic rideshare policy".to_owned(),
        );
    }
    if let Some(max_mass) = constraints.max_launch_wet_mass_kg
        && spec.launch_wet_mass_kg() > max_mass
    {
        reasons.push(format!(
            "launch wet mass {:.1} kg exceeds {:.1} kg rideshare port limit",
            spec.launch_wet_mass_kg(),
            max_mass
        ));
    }
    if raw.mass_conservation_exempt {
        reasons.push("ODE reported mass_conservation_exempt == true".to_owned());
    }
    reasons
}

fn mission_err(detail: &str) -> ScenarioError {
    ScenarioError::OrbitalMission {
        detail: detail.to_owned(),
    }
}
