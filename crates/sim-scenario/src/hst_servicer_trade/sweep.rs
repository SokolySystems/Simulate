//! Multi-candidate Pareto trade engine, `(PV area x EP power)` feasibility mapper,
//! and parametric sweep helpers.

use sim_orbital::{BuiltinSolarSystem2026_2028, ForceModel};

use crate::ScenarioError;

use super::{
    cots::{RideshareTier, find_cots_engine},
    physics::{ServicerEvaluationReport, ServicerMissionConstraints, evaluate_with_solar},
    solar_power::{SolarArrayPointing, size_cots_candidate},
    spec::ParametricServicerSpec,
};

const PV_AREA_GRID_M2: &[f64] = &[5.0, 8.0, 12.0, 18.0, 28.0, 45.0, 70.0];
const EP_POWER_GRID: &[(&str, f64)] = &[
    ("bht-600", 0.6),
    ("bht-1500", 1.5),
    ("2x-bht-1500", 3.0),
    ("bht-5000", 5.0),
    ("2x-bht-5000", 10.0),
];

/// Multi-candidate propulsion & sizing trade study summary.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeStudyReport {
    /// Mission constraints enforced during evaluation.
    pub constraints: ServicerMissionConstraints,
    /// Per-candidate physics evaluation reports in input order.
    pub evaluations: Vec<ServicerEvaluationReport>,
    /// Indices into `evaluations` of feasible Pareto-optimal candidates minimizing
    /// `(launch_wet_mass_kg, transfer_days)`.
    pub pareto_indices: Vec<usize>,
    /// Index of the lightest feasible chemical (`Monopropellant` / `Bipropellant`) candidate.
    pub best_chemical_index: Option<usize>,
    /// Index of the lightest feasible pure electric (`HallElectric` / `GriddedIon`) candidate.
    pub best_electric_index: Option<usize>,
    /// Index of the lightest feasible bimodal (`Bimodal`) candidate.
    pub best_bimodal_index: Option<usize>,
    /// Index of the overall lightest feasible candidate.
    pub lightest_feasible_index: Option<usize>,
    /// Index of the overall fastest feasible candidate.
    pub fastest_feasible_index: Option<usize>,
    /// Index of the lowest total mission ROM cost feasible candidate.
    pub lowest_cost_feasible_index: Option<usize>,
}

impl TradeStudyReport {
    /// Formats a clean ASCII comparison table of all evaluated servicer candidates.
    #[must_use]
    pub fn format_comparison_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{:<18} | {:<7} | {:>8} | {:>7} | {:>7} | {:>8} | {:>6} | {:>7} | {:>6} | {:>11} | {:>8} | {:>11} | Feasible\n",
            "Name", "Kind", "Wet(kg)", "Dry(kg)", "PropReq", "ThrustN", "Isp(s)", "Pwr(kW)",
            "Days", "PeakA(m/s2)", "T/Drag", "DragLoss",
        ));
        out.push_str(&format!("{}\n", "-".repeat(145)));
        for (idx, ev) in self.evaluations.iter().enumerate() {
            let star = if self.pareto_indices.contains(&idx) {
                "*"
            } else {
                ""
            };
            let feas = if ev.feasible {
                format!("YES{star}")
            } else {
                "NO".to_owned()
            };
            out.push_str(&format!(
                "{:<18} | {:<7} | {:>8.1} | {:>7.1} | {:>7.1} | {:>8.2} | {:>6.0} | {:>7.1} | {:>6} | {:>11.4} | {:>8} | {:>11.2} | {}\n",
                ev.spec.name, ev.spec.propulsion_kind.label(), ev.launch_wet_mass_kg,
                ev.total_dry_mass_kg, ev.required_propellant_kg, ev.spec.nominal_thrust_n,
                ev.spec.isp_s, ev.spec.electric_power_kw, fmt_days(ev.transfer_days),
                ev.peak_docked_accel_m_s2, fmt_t_drag(ev.thrust_to_drag_ratio),
                ev.drag_loss_m_s, feas,
            ));
        }
        out
    }

    /// Formats a COTS rideshare, photovoltaic area, eclipse duty, and ROM cost trade table.
    #[must_use]
    pub fn format_cots_comparison_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{:<18} | {:<5} | {:>7} | {:>7} | {:>7} | {:>7} | {:>8} | {:>11} | {:>6} | {:<10} | {:>7} | Feasible\n",
            "Engine", "Toxic", "Wet(kg)", "Dry(kg)", "PropReq", "PV(m^2)", "MinPV",
            "EclipseDuty", "Days", "Rideshare", "ROM($M)",
        ));
        out.push_str(&format!("{}\n", "-".repeat(134)));
        for (idx, ev) in self.evaluations.iter().enumerate() {
            let star = if self.pareto_indices.contains(&idx) {
                "*"
            } else {
                ""
            };
            let feas = if ev.feasible {
                format!("YES{star}")
            } else {
                "NO".to_owned()
            };
            let duty_pct = ev.solar_power_budget.worst_case_sunlit_frac * 100.0;
            out.push_str(&format!(
                "{:<18} | {:<5} | {:>7.1} | {:>7.1} | {:>7.1} | {:>7.1} | {:>8.2} | {:>10.1}% | {:>6} | {:<10} | {:>7.2} | {}\n",
                ev.spec.name, ev.toxicity.label(), ev.launch_wet_mass_kg,
                ev.total_dry_mass_kg, ev.required_propellant_kg, ev.spec.solar_array_area_m2,
                ev.solar_power_budget.min_required_pv_area_m2, duty_pct,
                fmt_days(ev.transfer_days), ev.rideshare_tier.label(),
                ev.cost_breakdown.total_mission_rom_musd, feas,
            ));
        }
        out
    }
}

/// Evaluates all `candidates` against `constraints` and extracts the Pareto frontier
/// (`launch_wet_mass_kg` vs `transfer_days`) plus chemical/electric/bimodal/cost winners.
pub fn run_hst_servicer_trade_study(
    candidates: &[ParametricServicerSpec],
    constraints: &ServicerMissionConstraints,
) -> Result<TradeStudyReport, ScenarioError> {
    constraints.validate()?;
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;

    let mut evaluations = Vec::with_capacity(candidates.len());
    for spec in candidates {
        evaluations.push(evaluate_with_solar(
            spec,
            constraints,
            &solar,
            &force_model,
        )?);
    }

    let pareto_indices = compute_pareto_indices(&evaluations);
    let best_chemical_index =
        find_best_index(&evaluations, |e| e.spec.propulsion_kind.is_chemical());
    let best_electric_index =
        find_best_index(&evaluations, |e| e.spec.propulsion_kind.is_electric());
    let best_bimodal_index = find_best_index(&evaluations, |e| e.spec.propulsion_kind.is_bimodal());
    let lightest_feasible_index = find_best_index(&evaluations, |_| true);
    let fastest_feasible_index = evaluations
        .iter()
        .enumerate()
        .filter(|(_, e)| e.feasible)
        .min_by(|(_, a), (_, b)| a.transfer_days.total_cmp(&b.transfer_days))
        .map(|(idx, _)| idx);
    let lowest_cost_feasible_index = evaluations
        .iter()
        .enumerate()
        .filter(|(_, e)| e.feasible)
        .min_by(|(_, a), (_, b)| {
            a.cost_breakdown
                .total_mission_rom_musd
                .total_cmp(&b.cost_breakdown.total_mission_rom_musd)
        })
        .map(|(idx, _)| idx);

    Ok(TradeStudyReport {
        constraints: *constraints,
        evaluations,
        pareto_indices,
        best_chemical_index,
        best_electric_index,
        best_bimodal_index,
        lightest_feasible_index,
        fastest_feasible_index,
        lowest_cost_feasible_index,
    })
}

/// Single grid point in the `(PV area m^2 x EP power kW)` feasibility region map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PvPowerFeasibilityPoint {
    /// Declared solar array planform area (`m^2`).
    pub pv_area_m2: f64,
    /// Declared EP thruster discharge power (`kW`).
    pub ep_power_kw: f64,
    /// Nominal vacuum EP thrust (`N`).
    pub nominal_thrust_n: f64,
    /// Fraction of nominal thrust duty sustainable by `pv_area_m2` (`<= 1.0`).
    pub pv_throttle_scale: f64,
    /// Minimum PV area required to power full nominal EP thrust + bus (`m^2`).
    pub min_required_pv_area_m2: f64,
    /// Minimum station thrust-to-drag ratio.
    pub thrust_to_drag_ratio: f64,
    /// Coupled reboost transfer duration (`days`).
    pub transfer_days: f64,
    /// Servicer launch wet mass (`kg`).
    pub launch_wet_mass_kg: f64,
    /// Classified 28.5-degree rideshare tier.
    pub rideshare_tier: RideshareTier,
    /// `true` iff mission constraints pass.
    pub feasible: bool,
    /// Dominant physical regime label (`OK(E320)`, `PV-STARVED`, `TIME>CAP`, `DRAG-STALL`, `MASS>CAP`).
    pub regime_label: &'static str,
}

/// Complete `(PV area m^2 x EP power kW)` feasibility region map.
#[derive(Debug, Clone, PartialEq)]
pub struct PvPowerFeasibilityRegion {
    /// Solar array areas swept (`m^2`).
    pub pv_areas_m2: Vec<f64>,
    /// EP discharge powers swept (`kW`).
    pub ep_powers_kw: Vec<f64>,
    /// Grid points in `(pv_area, ep_power)` row-major order.
    pub points: Vec<PvPowerFeasibilityPoint>,
}

impl PvPowerFeasibilityRegion {
    /// Formats a `(PV area x EP power)` feasibility matrix table.
    #[must_use]
    pub fn format_matrix_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{:<8}", "PV(m^2)"));
        for &p_kw in &self.ep_powers_kw {
            out.push_str(&format!(" | {:^23}", format!("{p_kw:.1} kW")));
        }
        out.push('\n');
        out.push_str(&format!(
            "{}\n",
            "-".repeat(10 + self.ep_powers_kw.len() * 26)
        ));
        let ncols = self.ep_powers_kw.len();
        for (r, &area) in self.pv_areas_m2.iter().enumerate() {
            out.push_str(&format!("{:<8.0}", area));
            for c in 0..ncols {
                if let Some(pt) = self.points.get(r * ncols + c) {
                    let cell = format!(
                        "{:<10} {:>4.0}% {:>5}d",
                        pt.regime_label,
                        pt.pv_throttle_scale * 100.0,
                        fmt_days_short(pt.transfer_days),
                    );
                    out.push_str(&format!(" | {:<23}", cell));
                }
            }
            out.push('\n');
        }
        out
    }
}

/// Sweeps `(PV area m^2 in [5, 8, 12, 18, 28, 45, 70]) x (EP power kW in [0.6, 1.5, 3.0, 5.0, 10.0])`
/// using real COTS Hall engines to map PV-starved, timeline-feasible, and mass-capped regions.
pub fn map_pv_power_feasibility_region(
    pointing: SolarArrayPointing,
    constraints: &ServicerMissionConstraints,
) -> Result<PvPowerFeasibilityRegion, ScenarioError> {
    constraints.validate()?;
    let eval_constraints = ServicerMissionConstraints {
        verify_multi_orbit_spiral: false,
        ..*constraints
    };
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    let mut points = Vec::with_capacity(PV_AREA_GRID_M2.len() * EP_POWER_GRID.len());
    for &pv_area_m2 in PV_AREA_GRID_M2 {
        for &(eng_id, p_kw) in EP_POWER_GRID {
            let engine = find_cots_engine(eng_id).ok_or_else(|| ScenarioError::OrbitalMission {
                detail: format!("missing COTS engine `{eng_id}`"),
            })?;
            let mut spec = size_cots_candidate(engine, eval_constraints.mission_mode);
            spec.solar_array_area_m2 = pv_area_m2;
            spec.array_pointing = pointing;
            spec.propulsion_eps_dry_mass_kg = engine.total_propulsion_dry_mass_kg()
                + pv_area_m2 * 2.6
                + 0.10 * spec.propellant_capacity_kg;
            let rep = evaluate_with_solar(&spec, &eval_constraints, &solar, &force_model)?;
            points.push(PvPowerFeasibilityPoint {
                pv_area_m2,
                ep_power_kw: p_kw,
                nominal_thrust_n: engine.total_thrust_n,
                pv_throttle_scale: rep.solar_power_budget.pv_throttle_scale,
                min_required_pv_area_m2: rep.solar_power_budget.min_required_pv_area_m2,
                thrust_to_drag_ratio: rep.thrust_to_drag_ratio,
                transfer_days: rep.transfer_days,
                launch_wet_mass_kg: rep.launch_wet_mass_kg,
                rideshare_tier: rep.rideshare_tier,
                feasible: rep.feasible,
                regime_label: classify_regime(&rep, &eval_constraints),
            });
        }
    }
    Ok(PvPowerFeasibilityRegion {
        pv_areas_m2: PV_AREA_GRID_M2.to_vec(),
        ep_powers_kw: EP_POWER_GRID.iter().map(|(_, p)| *p).collect(),
        points,
    })
}

fn classify_regime(
    rep: &ServicerEvaluationReport,
    constraints: &ServicerMissionConstraints,
) -> &'static str {
    if rep.feasible {
        return match rep.rideshare_tier {
            RideshareTier::EspaStandard200 => "OK(E200)",
            RideshareTier::EspaGrande320 => "OK(E320)",
            RideshareTier::HeavyPlate830 => "OK(H830)",
            RideshareTier::DedicatedOrCustom => "OK(DED)",
        };
    }
    if rep.thrust_to_drag_ratio < 1.25 {
        "DRAG-STALL"
    } else if rep.solar_power_budget.pv_throttle_scale < 0.98
        && rep.transfer_days > constraints.max_reboost_days
    {
        "PV-STARVED"
    } else if rep.transfer_days > constraints.max_reboost_days {
        "TIME>CAP"
    } else {
        "MASS>CAP"
    }
}

/// Evaluates a Cartesian grid of `(dry_mass_kg, thrust_n, isp_s)` over a `base`
/// [`ParametricServicerSpec`], preserving bus/EPS dry-mass proportions and scaling electric
/// solar-array power/area proportionally when `base` uses electric primary propulsion.
pub fn sweep_servicer_parameters(
    base: &ParametricServicerSpec,
    dry_masses_kg: &[f64],
    thrusts_n: &[f64],
    isps_s: &[f64],
    constraints: &ServicerMissionConstraints,
) -> Result<Vec<ServicerEvaluationReport>, ScenarioError> {
    base.validate()?;
    constraints.validate()?;
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    let base_dry = base.total_dry_mass_kg().max(1.0);
    let bus_frac = base.bus_dry_mass_kg / base_dry;
    let base_jet_power = (base.nominal_thrust_n * base.isp_s).max(1.0e-6);

    let mut results = Vec::with_capacity(dry_masses_kg.len() * thrusts_n.len() * isps_s.len());
    for &dry_kg in dry_masses_kg {
        for &thrust_n in thrusts_n {
            for &isp_s in isps_s {
                let mut candidate = base.clone();
                candidate.name = format!("{}-m{dry_kg:.0}-T{thrust_n:.2}-I{isp_s:.0}", base.name);
                candidate.bus_dry_mass_kg = dry_kg * bus_frac;
                candidate.propulsion_eps_dry_mass_kg = dry_kg * (1.0 - bus_frac);
                candidate.nominal_thrust_n = thrust_n;
                candidate.isp_s = isp_s;
                if base.propulsion_kind.uses_electric_primary() {
                    let scale = (thrust_n * isp_s) / base_jet_power;
                    candidate.electric_power_kw = base.electric_power_kw * scale;
                    candidate.solar_array_area_m2 = base.solar_array_area_m2 * scale;
                }
                results.push(evaluate_with_solar(
                    &candidate,
                    constraints,
                    &solar,
                    &force_model,
                )?);
            }
        }
    }
    Ok(results)
}

fn compute_pareto_indices(evaluations: &[ServicerEvaluationReport]) -> Vec<usize> {
    let mut pareto = Vec::new();
    for (i, a) in evaluations.iter().enumerate() {
        if !a.feasible {
            continue;
        }
        let dominated = evaluations.iter().enumerate().any(|(j, b)| {
            i != j
                && b.feasible
                && b.launch_wet_mass_kg <= a.launch_wet_mass_kg
                && b.transfer_days <= a.transfer_days
                && (b.launch_wet_mass_kg < a.launch_wet_mass_kg
                    || b.transfer_days < a.transfer_days)
        });
        if !dominated {
            pareto.push(i);
        }
    }
    pareto
}

fn find_best_index<F>(evaluations: &[ServicerEvaluationReport], pred: F) -> Option<usize>
where
    F: Fn(&ServicerEvaluationReport) -> bool,
{
    evaluations
        .iter()
        .enumerate()
        .filter(|(_, e)| e.feasible && pred(e))
        .min_by(|(_, a), (_, b)| a.launch_wet_mass_kg.total_cmp(&b.launch_wet_mass_kg))
        .map(|(idx, _)| idx)
}

fn fmt_days(days: f64) -> String {
    if days.is_finite() {
        format!("{days:.2}")
    } else {
        "INF".to_owned()
    }
}

fn fmt_days_short(days: f64) -> String {
    if !days.is_finite() {
        "INF".to_owned()
    } else if days >= 999.0 {
        format!("{days:.0}")
    } else {
        format!("{days:.1}")
    }
}

fn fmt_t_drag(ratio: f64) -> String {
    if ratio > 9_999.0 {
        format!("{ratio:.0}")
    } else {
        format!("{ratio:.1}")
    }
}
