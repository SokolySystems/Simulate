//! Parametric servicer vehicle specification and engineering scaling models for
//! `HST` (`NORAD 20580`) reboost trade studies.

use sim_orbital::STANDARD_GRAVITY_G0_M_S2;

use crate::ScenarioError;

use super::{
    cots::{CotsEngineSpec, PropellantToxicity},
    solar_power::SolarArrayPointing,
};

const DEFAULT_SOLO_RENDEZVOUS_DV_M_S: f64 = 95.0;
const DEFAULT_DISPOSAL_DV_M_S: f64 = 155.0;
const SOLAR_ARRAY_W_PER_M2: f64 = 220.0;
const PV_SPECIFIC_MASS_KG_M2: f64 = 2.6;

/// Propulsion architecture category for a parametric `HST` servicer vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropulsionKind {
    /// Storable hydrazine or green monopropellant (`Isp ~ 220-245 s`).
    Monopropellant,
    /// Storable hypergolic or green bipropellant (`Isp ~ 285-325 s`).
    Bipropellant,
    /// Hall-effect xenon/krypton electric propulsion (`Isp ~ 1,500-2,100 s`).
    HallElectric,
    /// Gridded electrostatic ion thruster (`Isp ~ 3,000-3,500 s`).
    GriddedIon,
    /// Bimodal electric primary reboost + green chemical kick engine for RPO & deorbit.
    Bimodal,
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
            Self::Bimodal => "Bimodal",
            Self::Custom => "Custom",
        }
    }

    /// Returns `true` for pure chemical propulsion (`Monopropellant` or `Bipropellant`).
    #[must_use]
    pub const fn is_chemical(self) -> bool {
        matches!(self, Self::Monopropellant | Self::Bipropellant)
    }

    /// Returns `true` for pure electric propulsion (`HallElectric` or `GriddedIon`).
    #[must_use]
    pub const fn is_electric(self) -> bool {
        matches!(self, Self::HallElectric | Self::GriddedIon)
    }

    /// Returns `true` for bimodal hybrid (EP primary + chemical kick) propulsion.
    #[must_use]
    pub const fn is_bimodal(self) -> bool {
        matches!(self, Self::Bimodal)
    }

    /// Returns `true` when the primary orbit-raising stage uses electric propulsion.
    #[must_use]
    pub const fn uses_electric_primary(self) -> bool {
        self.is_electric() || self.is_bimodal()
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
    /// Propulsion category (`Mono`, `Biprop`, `Hall-EP`, `Ion-EP`, `Bimodal`, `Custom`).
    pub propulsion_kind: PropulsionKind,
    /// Primary propellant toxicity classification.
    pub toxicity: PropellantToxicity,
    /// Optional COTS engine identifier from [`crate::cots_engine_catalog`].
    pub cots_engine_id: Option<&'static str>,
    /// Structural bus, avionics, GNC sensors, `APAS-95`/`SCM` capture mechanism, and harness (`kg`).
    pub bus_dry_mass_kg: f64,
    /// Thrusters, PPU, propellant tanks, feed lines, and solar array mass (`kg`).
    pub propulsion_eps_dry_mass_kg: f64,
    /// Usable primary-stage propellant capacity at launch (`kg`).
    pub propellant_capacity_kg: f64,
    /// Nominal vacuum primary-engine thrust (`N`).
    pub nominal_thrust_n: f64,
    /// Primary-stage specific impulse $I_{\text{sp}}$ (`s`).
    pub isp_s: f64,
    /// Available EP discharge electrical power (`kW`, `0` or bus-only for chemical).
    pub electric_power_kw: f64,
    /// Solar array articulation / sun-pointing architecture.
    pub array_pointing: SolarArrayPointing,
    /// Orbit-averaged servicer hull cross-sectional area for drag and SRP (`m^2`).
    pub body_drag_area_m2: f64,
    /// Deployed solar array planform area contributing to power, drag, and SRP (`m^2`).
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
    /// Optional bimodal secondary chemical kick engine thrust (`N`, `0.0` for single-mode).
    pub secondary_kick_thrust_n: f64,
    /// Optional bimodal secondary chemical kick specific impulse (`s`, `0.0` for single-mode).
    pub secondary_kick_isp_s: f64,
    /// Optional bimodal secondary chemical kick propellant capacity (`kg`, `0.0` for single-mode).
    pub secondary_kick_propellant_kg: f64,
    /// Optional bimodal secondary kick propellant toxicity.
    pub secondary_kick_toxicity: Option<PropellantToxicity>,
}

impl Default for ParametricServicerSpec {
    fn default() -> Self {
        Self::sized_electric(
            "Default-Hall",
            PropulsionKind::HallElectric,
            0.30,
            1_600.0,
            5.0,
            180.0,
            EclipseThrustPolicy::SunlitOnly,
        )
    }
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
            toxicity: PropellantToxicity::HypergolicToxic,
            cots_engine_id: None,
            bus_dry_mass_kg: 420.0,
            propulsion_eps_dry_mass_kg,
            propellant_capacity_kg: cap,
            nominal_thrust_n: thrust,
            isp_s,
            electric_power_kw,
            array_pointing: SolarArrayPointing::TwoAxisSunTracking,
            body_drag_area_m2: 4.0 + 0.003 * cap,
            solar_array_area_m2: (electric_power_kw * 1_000.0) / SOLAR_ARRAY_W_PER_M2,
            cd: 2.2,
            cr: 1.25,
            eclipse_policy: EclipseThrustPolicy::Continuous,
            max_docked_accel_m_s2,
            solo_rendezvous_dv_m_s: DEFAULT_SOLO_RENDEZVOUS_DV_M_S,
            post_mission_disposal_dv_m_s: DEFAULT_DISPOSAL_DV_M_S,
            secondary_kick_thrust_n: 0.0,
            secondary_kick_isp_s: 0.0,
            secondary_kick_propellant_kg: 0.0,
            secondary_kick_toxicity: None,
        }
    }

    /// Builds a parametrically sized electric-propulsion servicer (`HallElectric` or `GriddedIon`).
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
            toxicity: PropellantToxicity::InertGas,
            cots_engine_id: None,
            bus_dry_mass_kg: 450.0,
            propulsion_eps_dry_mass_kg,
            propellant_capacity_kg: cap,
            nominal_thrust_n: nominal_thrust_n.max(0.0),
            isp_s,
            electric_power_kw: p_kw,
            array_pointing: SolarArrayPointing::TwoAxisSunTracking,
            body_drag_area_m2: 4.0 + 0.003 * cap,
            solar_array_area_m2: (p_kw * 1_000.0) / SOLAR_ARRAY_W_PER_M2,
            cd: 2.2,
            cr: 1.25,
            eclipse_policy,
            max_docked_accel_m_s2: 0.25,
            solo_rendezvous_dv_m_s: DEFAULT_SOLO_RENDEZVOUS_DV_M_S,
            post_mission_disposal_dv_m_s: DEFAULT_DISPOSAL_DV_M_S,
            secondary_kick_thrust_n: 0.0,
            secondary_kick_isp_s: 0.0,
            secondary_kick_propellant_kg: 0.0,
            secondary_kick_toxicity: None,
        }
    }

    /// Constructs a compact ESPA/rideshare-capable servicer from a real [`CotsEngineSpec`].
    #[must_use]
    pub fn from_cots(
        engine: &CotsEngineSpec,
        primary_prop_kg: f64,
        secondary_kick_prop_kg: f64,
        solar_array_area_m2: f64,
        array_pointing: SolarArrayPointing,
        eclipse_policy: EclipseThrustPolicy,
        max_docked_accel_m_s2: f64,
    ) -> Self {
        let pri = primary_prop_kg.max(0.0);
        let kick = secondary_kick_prop_kg.max(0.0);
        let total_prop = pri + kick;
        let pv_area = solar_array_area_m2.max(0.0);
        let tank_mass = if engine.propulsion_kind.uses_electric_primary() {
            0.10 * pri + 0.08 * kick
        } else {
            0.08 * total_prop
        };
        let batt_mass = match eclipse_policy {
            EclipseThrustPolicy::BatteryBuffered {
                max_eclipse_duty_frac,
            } => 6.0 * engine.ep_input_power_kw * max_eclipse_duty_frac.clamp(0.0, 1.0),
            EclipseThrustPolicy::SunlitOnly | EclipseThrustPolicy::Continuous => 0.0,
        };
        let propulsion_eps_dry_mass_kg = engine.total_propulsion_dry_mass_kg()
            + pv_area * PV_SPECIFIC_MASS_KG_M2
            + tank_mass
            + batt_mass;
        let (kick_f, kick_isp, kick_tox) = match engine.secondary_kick {
            Some(k) => (k.thrust_n, k.isp_s, Some(k.toxicity)),
            None => (0.0, 0.0, None),
        };
        Self {
            name: engine.name.to_owned(),
            propulsion_kind: engine.propulsion_kind,
            toxicity: engine.toxicity,
            cots_engine_id: Some(engine.id),
            bus_dry_mass_kg: 120.0 + 0.025 * total_prop,
            propulsion_eps_dry_mass_kg,
            propellant_capacity_kg: pri,
            nominal_thrust_n: engine.total_thrust_n,
            isp_s: engine.isp_s,
            electric_power_kw: engine.ep_input_power_kw,
            array_pointing,
            body_drag_area_m2: 2.5 + 0.002 * total_prop,
            solar_array_area_m2: pv_area,
            cd: 2.2,
            cr: 1.25,
            eclipse_policy,
            max_docked_accel_m_s2,
            solo_rendezvous_dv_m_s: DEFAULT_SOLO_RENDEZVOUS_DV_M_S,
            post_mission_disposal_dv_m_s: DEFAULT_DISPOSAL_DV_M_S,
            secondary_kick_thrust_n: kick_f,
            secondary_kick_isp_s: kick_isp,
            secondary_kick_propellant_kg: kick,
            secondary_kick_toxicity: kick_tox,
        }
    }

    /// Total servicer dry mass (`bus_dry_mass_kg + propulsion_eps_dry_mass_kg`, `kg`).
    #[must_use]
    pub fn total_dry_mass_kg(&self) -> f64 {
        self.bus_dry_mass_kg + self.propulsion_eps_dry_mass_kg
    }

    /// Combined primary + bimodal kick propellant capacity (`kg`).
    #[must_use]
    pub fn total_propellant_capacity_kg(&self) -> f64 {
        self.propellant_capacity_kg + self.secondary_kick_propellant_kg
    }

    /// Launch wet mass (`total_dry_mass_kg() + total_propellant_capacity_kg()`, `kg`).
    #[must_use]
    pub fn launch_wet_mass_kg(&self) -> f64 {
        self.total_dry_mass_kg() + self.total_propellant_capacity_kg()
    }

    /// Effective primary exhaust velocity $v_e = I_{\text{sp}}\,g_0$ (`m/s`).
    #[must_use]
    pub fn exhaust_velocity_m_s(&self) -> f64 {
        self.isp_s * STANDARD_GRAVITY_G0_M_S2
    }

    /// Combined servicer aerodynamic/SRP reference area (`body_drag_area_m2 + solar_array_area_m2`, `m^2`).
    #[must_use]
    pub fn total_drag_area_m2(&self) -> f64 {
        self.body_drag_area_m2 + self.solar_array_area_m2
    }

    /// Combined propellant toxicity rating across primary and optional secondary kick stage.
    #[must_use]
    pub const fn combined_toxicity(&self) -> PropellantToxicity {
        self.toxicity.combined(self.secondary_kick_toxicity)
    }

    /// Final-stage thrust available for targeted controlled deorbit (`N`).
    #[must_use]
    pub fn deorbit_burn_thrust_n(&self) -> f64 {
        if self.secondary_kick_thrust_n > 0.0 {
            self.secondary_kick_thrust_n
        } else {
            self.nominal_thrust_n
        }
    }

    /// Validates all physical parameters and eclipse duty bounds.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        for (val, label) in [
            (self.bus_dry_mass_kg, "bus_dry_mass_kg"),
            (self.propellant_capacity_kg, "propellant_capacity_kg"),
            (self.nominal_thrust_n, "nominal_thrust_n"),
            (self.isp_s, "isp_s"),
            (self.cd, "cd"),
            (self.cr, "cr"),
            (self.max_docked_accel_m_s2, "max_docked_accel_m_s2"),
        ] {
            if !val.is_finite() || val <= 0.0 {
                return Err(spec_err(&format!("{label} must be finite and > 0")));
            }
        }
        for (val, label) in [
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
            (self.secondary_kick_thrust_n, "secondary_kick_thrust_n"),
            (self.secondary_kick_isp_s, "secondary_kick_isp_s"),
            (
                self.secondary_kick_propellant_kg,
                "secondary_kick_propellant_kg",
            ),
        ] {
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
    [
        (
            "Mono-200N",
            PropulsionKind::Monopropellant,
            200.0,
            225.0,
            550.0,
            0.25,
        ),
        (
            "Mono-1500N",
            PropulsionKind::Monopropellant,
            1_500.0,
            225.0,
            550.0,
            0.25,
        ),
        (
            "Biprop-440N",
            PropulsionKind::Bipropellant,
            440.0,
            315.0,
            450.0,
            0.25,
        ),
        (
            "Biprop-2000N-Cap",
            PropulsionKind::Bipropellant,
            2_000.0,
            315.0,
            450.0,
            0.25,
        ),
        (
            "Biprop-4000N-Cap",
            PropulsionKind::Bipropellant,
            4_000.0,
            315.0,
            450.0,
            0.25,
        ),
    ]
    .into_iter()
    .map(|(n, k, f, isp, cap, amax)| {
        ParametricServicerSpec::sized_chemical(n, k, f, isp, cap, amax)
    })
    .collect()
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
