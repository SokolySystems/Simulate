//! Multi-candidate Pareto trade engine and parametric parameter sweep helpers.

use sim_orbital::{BuiltinSolarSystem2026_2028, ForceModel};

use crate::ScenarioError;

use super::{
    physics::{ServicerEvaluationReport, ServicerMissionConstraints, evaluate_with_solar},
    spec::ParametricServicerSpec,
};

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
    /// Index of the lightest feasible electric (`HallElectric` / `GriddedIon`) candidate.
    pub best_electric_index: Option<usize>,
    /// Index of the overall lightest feasible candidate.
    pub lightest_feasible_index: Option<usize>,
    /// Index of the overall fastest feasible candidate.
    pub fastest_feasible_index: Option<usize>,
}

impl TradeStudyReport {
    /// Formats a clean ASCII comparison table of all evaluated servicer candidates.
    #[must_use]
    pub fn format_comparison_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{:<18} | {:<7} | {:>8} | {:>7} | {:>7} | {:>8} | {:>6} | {:>7} | {:>6} | {:>11} | {:>8} | {:>11} | Feasible\n",
            "Name",
            "Kind",
            "Wet(kg)",
            "Dry(kg)",
            "PropReq",
            "ThrustN",
            "Isp(s)",
            "Pwr(kW)",
            "Days",
            "PeakA(m/s2)",
            "T/Drag",
            "DragLoss",
        ));
        out.push_str(&format!("{}\n", "-".repeat(145)));
        for (idx, ev) in self.evaluations.iter().enumerate() {
            let star = if self.pareto_indices.contains(&idx) {
                "*"
            } else {
                ""
            };
            let days_str = if ev.transfer_days.is_finite() {
                format!("{:.2}", ev.transfer_days)
            } else {
                "INF".to_owned()
            };
            let t_drag_str = if ev.thrust_to_drag_ratio > 9_999.0 {
                format!("{:.0}", ev.thrust_to_drag_ratio)
            } else {
                format!("{:.1}", ev.thrust_to_drag_ratio)
            };
            let feas_str = if ev.feasible {
                format!("YES{star}")
            } else {
                "NO".to_owned()
            };
            out.push_str(&format!(
                "{:<18} | {:<7} | {:>8.1} | {:>7.1} | {:>7.1} | {:>8.2} | {:>6.0} | {:>7.1} | {:>6} | {:>11.4} | {:>8} | {:>11.2} | {}\n",
                ev.spec.name,
                ev.spec.propulsion_kind.label(),
                ev.launch_wet_mass_kg,
                ev.total_dry_mass_kg,
                ev.required_propellant_kg,
                ev.spec.nominal_thrust_n,
                ev.spec.isp_s,
                ev.spec.electric_power_kw,
                days_str,
                ev.peak_docked_accel_m_s2,
                t_drag_str,
                ev.drag_loss_m_s,
                feas_str,
            ));
        }
        out
    }
}

/// Evaluates all `candidates` against `constraints` and extracts the Pareto frontier
/// (`launch_wet_mass_kg` vs `transfer_days`) plus chemical/electric winners.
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
    let lightest_feasible_index = find_best_index(&evaluations, |_| true);
    let fastest_feasible_index = evaluations
        .iter()
        .enumerate()
        .filter(|(_, e)| e.feasible)
        .min_by(|(_, a), (_, b)| a.transfer_days.total_cmp(&b.transfer_days))
        .map(|(idx, _)| idx);

    Ok(TradeStudyReport {
        constraints: *constraints,
        evaluations,
        pareto_indices,
        best_chemical_index,
        best_electric_index,
        lightest_feasible_index,
        fastest_feasible_index,
    })
}

/// Evaluates a Cartesian grid of `(dry_mass_kg, thrust_n, isp_s)` over a `base`
/// [`ParametricServicerSpec`], preserving bus/EPS dry-mass proportions and scaling electric
/// solar-array power/area proportionally when `base` is an electric propulsion vehicle.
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
                if base.propulsion_kind.is_electric() {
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
