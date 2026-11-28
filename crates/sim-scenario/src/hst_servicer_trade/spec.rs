//! Parametric servicer vehicle specification and engineering scaling models for
//! `HST` (`NORAD 20580`) reboost trade studies.

use sim_orbital::STANDARD_GRAVITY_G0_M_S2;

use crate::ScenarioError;

const DEFAULT_SOLO_RENDEZVOUS_DV_M_S: f64 = 95.0;
const DEFAULT_DISPOSAL_DV_M_S: f64 = 110.0;
const SOLAR_ARRAY_W_PER_M2: f64 = 220.0;

/// Propulsion architecture category for a parametric `HST` servicer vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropulsionKind {
    /// Storable hydrazine monopropellant (`Isp ~ 220-235 s`).
    Monopropellant,
    /// Storable hypergolic bipropellant (`NTO/MMH`, `Isp ~ 310-325 s`).
    Bipropellant,
    /// Hall-effect xenon/krypton electric propulsion (`Isp ~ 1,500-1,800 s`).
    HallElectric,
    /// Gridded electrostatic ion thruster (`Isp ~ 3,000-3,500 s`).
    GriddedIon,
    /// User-defined arbitrary parametric propulsion point.
    Custom,
}

impl PropulsionKind {
    /// Short human-readable label for ASCII trade tables and summaries.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Monopropellant => "Mono",
            Self::Bipropellant => "Biprop",
            Self::HallElectric => "Hall-EP",
            Self::GriddedIon => "Ion-EP",
            Self::Custom => "Custom",
        }
    }

    /// Returns `true` for chemical propulsion architectures (`Monopropellant` or `Bipropellant`).
    #[must_use]
    pub const fn is_chemical(self) -> bool {
        matches!(self, Self::Monopropellant | Self::Bipropellant)
    }

    /// Returns `true` for electric propulsion architectures (`HallElectric` or `GriddedIon`).
    #[must_use]
    pub const fn is_electric(self) -> bool {
        matches!(self, Self::HallElectric | Self::GriddedIon)
    }
}

/// How orbital eclipse (`SolarFluxModel` umbra/penumbra) gates main-engine thrust.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EclipseThrustPolicy {
    /// Thrust scales directly with the visible solar disc fraction (`0` in umbra).
    SunlitOnly,
    /// Batteries sustain up to `max_eclipse_duty_frac` (clamped to `[0.0, 1.0]`) during eclipse.
    BatteryBuffered {
        /// Fraction of nominal thrust sustained during full umbra (`[0.0, 1.0]`).
        max_eclipse_duty_frac: f64,
    },
    /// Thrust is independent of solar illumination (typical for chemical thrusters).
    Continuous,
}

/// Fully configurable parametric servicer spacecraft specification.
///
/// All fields are public so callers can freely sweep or override any physical parameter
/// before passing the vehicle to [`crate::evaluate_hst_servicer`] or
/// [`crate::run_hst_servicer_trade_study`].
#[derive(Debug, Clone, PartialEq)]
pub struct ParametricServicerSpec {
    /// Candidate label for reports and trade tables.
    pub name: String,
    /// Propulsion category (`Mono`, `Biprop`, `Hall-EP`, `Ion-EP`, `Custom`).
    pub propulsion_kind: PropulsionKind,
    /// Structural bus, avionics, GNC sensors, `APAS-95`/`SCM` capture mechanism, and harness (`kg`).
    pub bus_dry_mass_kg: f64,
    /// Thrusters, PPU, propellant tanks, feed lines, and solar array mass (`kg`).
    pub propulsion_eps_dry_mass_kg: f64,
    /// Usable onboard propellant capacity at launch (`kg`).
    pub propellant_capacity_kg: f64,
    /// Nominal vacuum main-engine thrust (`N`).
    pub nominal_thrust_n: f64,
    /// Specific impulse $I_{\text{sp}}$ (`s`).
    pub isp_s: f64,
    /// Available electrical power (`kW`).
    pub electric_power_kw: f64,
    /// Orbit-averaged servicer hull cross-sectional area for drag and SRP (`m^2`).
    pub body_drag_area_m2: f64,
    /// Deployed solar array planform area contributing to coupled drag and SRP (`m^2`).
    pub solar_array_area_m2: f64,
    /// Free-molecular aerodynamic drag coefficient $C_D$ (dimensionless).
    pub cd: f64,
    /// Solar radiation pressure reflectivity coefficient $C_R$ (dimensionless).
    pub cr: f64,
    /// Eclipse thrust-gating policy (`SunlitOnly`, `BatteryBuffered`, or `Continuous`).
    pub eclipse_policy: EclipseThrustPolicy,
    /// Servicer-enforced maximum proper acceleration while mated to `HST` (`m/s^2`).
    pub max_docked_accel_m_s2: f64,
    /// Pre-mate solo phasing, plane trim, and proximity rendezvous $\Delta v$ (`m/s`).
    pub solo_rendezvous_dv_m_s: f64,
    /// Post-undocking servicer controlled deorbit $\Delta v$ (`m/s`).
    pub post_mission_disposal_dv_m_s: f64,
}

impl ParametricServicerSpec {
    /// Builds a parametrically sized chemical servicer (`Monopropellant` or `Bipropellant`).
    #[must_use]
    pub fn sized_chemical(
        name: impl Into<String>,
        propulsion_kind: PropulsionKind,
        nominal_thrust_n: f64,
        isp_s: f64,
        propellant_capacity_kg: f64,
        max_docked_accel_m_s2: f64,
    ) -> Self {
        let cap = propellant_capacity_kg.max(0.0);
        let thrust = nominal_thrust_n.max(0.0);
        let electric_power_kw = 1.5;
        let propulsion_eps_dry_mass_kg = 45.0 + 0.09 * cap + 0.012 * thrust;
        Self {
            name: name.into(),
            propulsion_kind,
            bus_dry_mass_kg: 420.0,
            propulsion_eps_dry_mass_kg,
            propellant_capacity_kg: cap,
            nominal_thrust_n: thrust,
            isp_s,
            electric_power_kw,
            body_drag_area_m2: 4.0 + 0.003 * cap,
            solar_array_area_m2: (electric_power_kw * 1_000.0) / SOLAR_ARRAY_W_PER_M2,
            cd: 2.2,
            cr: 1.25,
            eclipse_policy: EclipseThrustPolicy::Continuous,
            max_docked_accel_m_s2,
            solo_rendezvous_dv_m_s: DEFAULT_SOLO_RENDEZVOUS_DV_M_S,
            post_mission_disposal_dv_m_s: DEFAULT_DISPOSAL_DV_M_S,
        }
    }

    /// Builds a parametrically sized electric-propulsion servicer (`HallElectric` or `GriddedIon`).
    ///
    /// Uses `~12 kg/kW` EPS + solar array specific mass (plus battery overhead when
    /// `BatteryBuffered`) and `220 W/m^2` effective solar array sizing so higher EP power
    /// increases coupled atmospheric drag.
    #[must_use]
    pub fn sized_electric(
        name: impl Into<String>,
        propulsion_kind: PropulsionKind,
        nominal_thrust_n: f64,
        isp_s: f64,
        electric_power_kw: f64,
        propellant_capacity_kg: f64,
        eclipse_policy: EclipseThrustPolicy,
    ) -> Self {
        let cap = propellant_capacity_kg.max(0.0);
        let p_kw = electric_power_kw.max(0.0);
        let batt_mass_kg = match eclipse_policy {
            EclipseThrustPolicy::BatteryBuffered {
                max_eclipse_duty_frac,
            } => 6.0 * p_kw * max_eclipse_duty_frac.clamp(0.0, 1.0),
            EclipseThrustPolicy::SunlitOnly | EclipseThrustPolicy::Continuous => 0.0,
        };
        let propulsion_eps_dry_mass_kg = 25.0 + 12.0 * p_kw + 0.10 * cap + batt_mass_kg;
        Self {
            name: name.into(),
            propulsion_kind,
            bus_dry_mass_kg: 450.0,
            propulsion_eps_dry_mass_kg,
            propellant_capacity_kg: cap,
            nominal_thrust_n: nominal_thrust_n.max(0.0),
            isp_s,
            electric_power_kw: p_kw,
            body_drag_area_m2: 4.0 + 0.003 * cap,
            solar_array_area_m2: (p_kw * 1_000.0) / SOLAR_ARRAY_W_PER_M2,
            cd: 2.2,
            cr: 1.25,
            eclipse_policy,
            max_docked_accel_m_s2: 0.25,
            solo_rendezvous_dv_m_s: DEFAULT_SOLO_RENDEZVOUS_DV_M_S,
            post_mission_disposal_dv_m_s: DEFAULT_DISPOSAL_DV_M_S,
        }
    }

    /// Total servicer dry mass (`bus_dry_mass_kg + propulsion_eps_dry_mass_kg`, `kg`).
    #[must_use]
    pub fn total_dry_mass_kg(&self) -> f64 {
        self.bus_dry_mass_kg + self.propulsion_eps_dry_mass_kg
    }

    /// Launch wet mass (`total_dry_mass_kg() + propellant_capacity_kg`, `kg`).
    #[must_use]
    pub fn launch_wet_mass_kg(&self) -> f64 {
        self.total_dry_mass_kg() + self.propellant_capacity_kg
    }

    /// Effective exhaust velocity $v_e = I_{\text{sp}}\,g_0$ (`m/s`).
    #[must_use]
    pub fn exhaust_velocity_m_s(&self) -> f64 {
        self.isp_s * STANDARD_GRAVITY_G0_M_S2
    }

    /// Combined servicer aerodynamic/SRP reference area (`body_drag_area_m2 + solar_array_area_m2`, `m^2`).
    #[must_use]
    pub fn total_drag_area_m2(&self) -> f64 {
        self.body_drag_area_m2 + self.solar_array_area_m2
    }

    /// Validates all physical parameters and eclipse duty bounds.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let positive_checks = [
            (self.bus_dry_mass_kg, "bus_dry_mass_kg"),
            (self.propellant_capacity_kg, "propellant_capacity_kg"),
            (self.nominal_thrust_n, "nominal_thrust_n"),
            (self.isp_s, "isp_s"),
            (self.cd, "cd"),
            (self.cr, "cr"),
            (self.max_docked_accel_m_s2, "max_docked_accel_m_s2"),
        ];
        for (val, label) in positive_checks {
            if !val.is_finite() || val <= 0.0 {
                return Err(spec_err(&format!("{label} must be finite and > 0")));
            }
        }
        let non_neg_checks = [
            (
                self.propulsion_eps_dry_mass_kg,
                "propulsion_eps_dry_mass_kg",
            ),
            (self.electric_power_kw, "electric_power_kw"),
            (self.body_drag_area_m2, "body_drag_area_m2"),
            (self.solar_array_area_m2, "solar_array_area_m2"),
            (self.solo_rendezvous_dv_m_s, "solo_rendezvous_dv_m_s"),
            (
                self.post_mission_disposal_dv_m_s,
                "post_mission_disposal_dv_m_s",
            ),
        ];
        for (val, label) in non_neg_checks {
            if !val.is_finite() || val < 0.0 {
                return Err(spec_err(&format!("{label} must be finite and >= 0")));
            }
        }
        if let EclipseThrustPolicy::BatteryBuffered {
            max_eclipse_duty_frac,
        } = self.eclipse_policy
            && (!max_eclipse_duty_frac.is_finite() || !(0.0..=1.0).contains(&max_eclipse_duty_frac))
        {
            return Err(spec_err(
                "max_eclipse_duty_frac must be finite and in [0.0, 1.0]",
            ));
        }
        Ok(())
    }
}

/// Returns a reference catalog of 14 chemical, Hall-effect, and gridded-ion `HST` servicer
/// candidates spanning `200 N..4,000 N` chemical and `0.25 N..2.0 N` electric propulsion.
#[must_use]
pub fn default_servicer_candidates() -> Vec<ParametricServicerSpec> {
    let mut all = default_chemical_candidates();
    all.extend(default_electric_candidates());
    all
}

fn default_chemical_candidates() -> Vec<ParametricServicerSpec> {
    vec![
        ParametricServicerSpec::sized_chemical(
            "Mono-200N",
            PropulsionKind::Monopropellant,
            200.0,
            225.0,
            550.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Mono-1500N",
            PropulsionKind::Monopropellant,
            1_500.0,
            225.0,
            550.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Biprop-440N",
            PropulsionKind::Bipropellant,
            440.0,
            315.0,
            450.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Biprop-2000N-Cap",
            PropulsionKind::Bipropellant,
            2_000.0,
            315.0,
            450.0,
            0.25,
        ),
        ParametricServicerSpec::sized_chemical(
            "Biprop-4000N-Cap",
            PropulsionKind::Bipropellant,
            4_000.0,
            315.0,
            450.0,
            0.25,
        ),
    ]
}

fn default_electric_candidates() -> Vec<ParametricServicerSpec> {
    let batt = EclipseThrustPolicy::BatteryBuffered {
        max_eclipse_duty_frac: 1.0,
    };
    let sun = EclipseThrustPolicy::SunlitOnly;
    let hall = PropulsionKind::HallElectric;
    let ion = PropulsionKind::GriddedIon;
    [
        ("Hall-5kW-Sun", hall, 0.30, 1_600.0, 5.0, 180.0, sun),
        ("Hall-10kW-Sun", hall, 0.60, 1_600.0, 10.0, 180.0, sun),
        ("Hall-10kW-Batt", hall, 0.60, 1_600.0, 10.0, 180.0, batt),
        ("Hall-20kW-Sun", hall, 1.20, 1_600.0, 20.0, 180.0, sun),
        ("Hall-20kW-Batt", hall, 1.20, 1_600.0, 20.0, 180.0, batt),
        ("Hall-35kW-Sun", hall, 2.00, 1_600.0, 35.0, 180.0, sun),
        ("Ion-7kW-Sun", ion, 0.25, 3_200.0, 7.0, 140.0, sun),
        ("Ion-14kW-Sun", ion, 0.50, 3_200.0, 14.0, 140.0, sun),
        ("Ion-28kW-Sun", ion, 1.00, 3_200.0, 28.0, 140.0, sun),
    ]
    .into_iter()
    .map(|(n, k, f, isp, p, cap, pol)| {
        ParametricServicerSpec::sized_electric(n, k, f, isp, p, cap, pol)
    })
    .collect()
}

fn spec_err(detail: &str) -> ScenarioError {
    ScenarioError::OrbitalMission {
        detail: detail.to_owned(),
    }
}
