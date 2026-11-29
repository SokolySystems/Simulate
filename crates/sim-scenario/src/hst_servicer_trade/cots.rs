//! Commercial Off-The-Shelf (COTS) propulsion catalog, 28.5-degree rideshare port
//! classification, range-safety toxicity rules, and mission ROM cost modeling.

use super::{
    spec::{ParametricServicerSpec, PropulsionKind},
    vehicle_model::estimate_cost_for_spec,
};

/// Propellant toxicity and range-safety handling classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropellantToxicity {
    /// Inert noble gas (`Xenon`, `Krypton`) — zero range-safety fueling restrictions.
    InertGas,
    /// Non-toxic green storable propellant (`LMP-103S`, `N2O/propene`, `HTP`).
    GreenStorable,
    /// Toxic hypergolic propellant (`Hydrazine`, `MON/N2H4`, `NTO/MMH`).
    HypergolicToxic,
}

impl PropellantToxicity {
    /// Short ASCII label for trade tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::InertGas => "Inert",
            Self::GreenStorable => "Green",
            Self::HypergolicToxic => "Toxic",
        }
    }

    /// Returns `true` when the propellant is hypergolic/toxic for rideshare range safety.
    #[must_use]
    pub const fn is_toxic(self) -> bool {
        matches!(self, Self::HypergolicToxic)
    }

    /// Combines primary and optional secondary kick toxicities (toxic dominates).
    #[must_use]
    pub const fn combined(self, secondary: Option<Self>) -> Self {
        match (self, secondary) {
            (Self::HypergolicToxic, _) | (_, Some(Self::HypergolicToxic)) => Self::HypergolicToxic,
            (Self::GreenStorable, _) | (_, Some(Self::GreenStorable)) => Self::GreenStorable,
            (Self::InertGas, None | Some(Self::InertGas)) => Self::InertGas,
        }
    }
}

/// Launch-vehicle port / rideshare mass tier for 28.5-degree inclined LEO deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RideshareTier {
    /// Standard ESPA port (`<= 200 kg` launch wet mass).
    EspaStandard200,
    /// ESPA Grande port (`<= 320 kg` launch wet mass).
    EspaGrande320,
    /// Heavy plate / XL rideshare port (`<= 830 kg` launch wet mass).
    HeavyPlate830,
    /// Exceeds standard rideshare ports (`> 830 kg`), requiring dedicated/custom launch.
    DedicatedOrCustom,
}

impl RideshareTier {
    /// Classifies a servicer by launch wet mass (`kg`).
    #[must_use]
    pub fn classify(launch_wet_mass_kg: f64) -> Self {
        if launch_wet_mass_kg <= 200.0 {
            Self::EspaStandard200
        } else if launch_wet_mass_kg <= 320.0 {
            Self::EspaGrande320
        } else if launch_wet_mass_kg <= 830.0 {
            Self::HeavyPlate830
        } else {
            Self::DedicatedOrCustom
        }
    }

    /// Short ASCII label for trade tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EspaStandard200 => "ESPA-200",
            Self::EspaGrande320 => "ESPA-320",
            Self::HeavyPlate830 => "Heavy-830",
            Self::DedicatedOrCustom => "Dedicated",
        }
    }

    /// Upper wet-mass limit (`kg`) for standard rideshare tiers (`None` for dedicated).
    #[must_use]
    pub const fn max_wet_mass_kg(self) -> Option<f64> {
        match self {
            Self::EspaStandard200 => Some(200.0),
            Self::EspaGrande320 => Some(320.0),
            Self::HeavyPlate830 => Some(830.0),
            Self::DedicatedOrCustom => None,
        }
    }
}

/// Secondary chemical kick stage used by bimodal EP + green-chemical hybrids.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChemicalKickSpec {
    /// Hardware name (`"Dawn B200"`).
    pub name: &'static str,
    /// Vacuum thrust (`N`).
    pub thrust_n: f64,
    /// Vacuum specific impulse (`s`).
    pub isp_s: f64,
    /// Thruster + feed dry mass (`kg`).
    pub dry_mass_kg: f64,
    /// Propulsion hardware ROM cost (`$M`).
    pub hardware_rom_musd: f64,
    /// Kick propellant toxicity.
    pub toxicity: PropellantToxicity,
    /// Propellant unit cost (`$M/kg`).
    pub propellant_cost_per_kg_musd: f64,
}

/// Flight-proven COTS propulsion subsystem specification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CotsEngineSpec {
    /// Short identifier.
    pub id: &'static str,
    /// Human-readable hardware name.
    pub name: &'static str,
    /// Propulsion category.
    pub propulsion_kind: PropulsionKind,
    /// Primary propellant toxicity.
    pub toxicity: PropellantToxicity,
    /// Number of thruster heads in the cluster.
    pub unit_count: u32,
    /// Combined nominal vacuum thrust (`N`).
    pub total_thrust_n: f64,
    /// Vacuum specific impulse (`s`).
    pub isp_s: f64,
    /// Nominal EP discharge electrical power (`kW`, `0.0` for chemical).
    pub ep_input_power_kw: f64,
    /// Total thruster mass (`kg`).
    pub thruster_mass_kg: f64,
    /// PPU + FCU (or chemical feed manifold) dry mass (`kg`).
    pub ppu_fcu_mass_kg: f64,
    /// Thruster(s) + PPU/feed hardware ROM cost (`$M`).
    pub hardware_rom_musd: f64,
    /// Primary propellant ROM unit cost (`$M/kg`).
    pub propellant_cost_per_kg_musd: f64,
    /// Optional green chemical kick stage for bimodal architectures.
    pub secondary_kick: Option<ChemicalKickSpec>,
}

impl CotsEngineSpec {
    /// Combined propulsion dry mass (`thruster + PPU/FCU + optional kick`, `kg`).
    #[must_use]
    pub fn total_propulsion_dry_mass_kg(&self) -> f64 {
        self.thruster_mass_kg
            + self.ppu_fcu_mass_kg
            + self.secondary_kick.map_or(0.0, |k| k.dry_mass_kg)
    }

    /// Combined propulsion hardware ROM cost (`$M`).
    #[must_use]
    pub fn total_hardware_rom_musd(&self) -> f64 {
        self.hardware_rom_musd + self.secondary_kick.map_or(0.0, |k| k.hardware_rom_musd)
    }

    /// Overall toxicity rating combining primary and secondary stages.
    #[must_use]
    pub const fn combined_toxicity(&self) -> PropellantToxicity {
        let sec = match self.secondary_kick {
            Some(k) => Some(k.toxicity),
            None => None,
        };
        self.toxicity.combined(sec)
    }
}

/// Parametric ROM cost model for 28.5-degree inclined rideshare launch, hardware,
/// range-safety surcharges, propellant, and active operations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RideshareCostModel {
    /// Base spacecraft bus + GNC + `APAS-95/SCM` capture mechanism ROM (`$M`).
    pub bus_base_rom_musd: f64,
    /// Space-qualified deployable solar array ROM per unit area (`$M/m^2`).
    pub pv_rom_musd_per_m2: f64,
    /// Active mission operations ROM cost per transfer day (`$M/day`).
    pub ops_rom_musd_per_day: f64,
    /// Toxic hypergolic fueling & range-safety surcharge (`$M`).
    pub toxic_range_safety_surcharge_musd: f64,
}

impl Default for RideshareCostModel {
    fn default() -> Self {
        Self {
            bus_base_rom_musd: 6.5,
            pv_rom_musd_per_m2: 0.18,
            ops_rom_musd_per_day: 0.015,
            toxic_range_safety_surcharge_musd: 1.8,
        }
    }
}

/// Mission ROM cost breakdown (`$M`) and rideshare port compatibility verdict.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CostBreakdown {
    /// Classified 28.5-degree rideshare port tier.
    pub rideshare_tier: RideshareTier,
    /// `true` iff compatible with rideshare port toxicity policy.
    pub rideshare_compatible: bool,
    /// Launch / rideshare integration ROM (`$M`).
    pub launch_cost_musd: f64,
    /// Toxic propellant range-safety fueling surcharge (`$M`).
    pub toxic_surcharge_musd: f64,
    /// Bus + COTS propulsion + PPU + solar array ROM (`$M`).
    pub hardware_rom_musd: f64,
    /// Required propellant ROM (`$M`).
    pub propellant_rom_musd: f64,
    /// Active flight operations ROM during transfer (`$M`).
    pub ops_cost_musd: f64,
    /// Total mission ROM (`$M`).
    pub total_mission_rom_musd: f64,
}

impl RideshareCostModel {
    /// Evaluates launch, range-safety, hardware, propellant, and active ops ROM (`$M`).
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn estimate(
        &self,
        launch_wet_mass_kg: f64,
        toxicity: PropellantToxicity,
        strict_non_toxic_rideshare: bool,
        solar_array_area_m2: f64,
        propulsion_hw_rom_musd: f64,
        primary_prop_kg: f64,
        primary_prop_cost_per_kg_musd: f64,
        kick_prop_kg: f64,
        kick_prop_cost_per_kg_musd: f64,
        transfer_days: f64,
    ) -> CostBreakdown {
        let tier = RideshareTier::classify(launch_wet_mass_kg);
        let launch_cost_musd = match tier {
            RideshareTier::EspaStandard200 => (0.0075 * launch_wet_mass_kg).max(1.4),
            RideshareTier::EspaGrande320 => (0.0075 * launch_wet_mass_kg).max(2.4),
            RideshareTier::HeavyPlate830 => 0.50 + 0.0082 * launch_wet_mass_kg,
            RideshareTier::DedicatedOrCustom => {
                15.0 + 0.012 * (launch_wet_mass_kg - 830.0).max(0.0)
            }
        };
        let toxic_surcharge_musd = if toxicity.is_toxic() {
            self.toxic_range_safety_surcharge_musd
        } else {
            0.0
        };
        let rideshare_compatible = !(strict_non_toxic_rideshare && toxicity.is_toxic());
        let hardware_rom_musd = self.bus_base_rom_musd
            + propulsion_hw_rom_musd
            + self.pv_rom_musd_per_m2 * solar_array_area_m2.max(0.0);
        let propellant_rom_musd = primary_prop_kg.max(0.0) * primary_prop_cost_per_kg_musd
            + kick_prop_kg.max(0.0) * kick_prop_cost_per_kg_musd;
        let ops_days = if transfer_days.is_finite() {
            transfer_days.max(0.0)
        } else {
            0.0
        };
        let ops_cost_musd = self.ops_rom_musd_per_day * ops_days;
        let total_mission_rom_musd = launch_cost_musd
            + toxic_surcharge_musd
            + hardware_rom_musd
            + propellant_rom_musd
            + ops_cost_musd;
        CostBreakdown {
            rideshare_tier: tier,
            rideshare_compatible,
            launch_cost_musd,
            toxic_surcharge_musd,
            hardware_rom_musd,
            propellant_rom_musd,
            ops_cost_musd,
            total_mission_rom_musd,
        }
    }

    /// Evaluates ROM cost directly for a [`ParametricServicerSpec`] and propellant splits.
    #[must_use]
    pub fn estimate_for_spec(
        &self,
        spec: &ParametricServicerSpec,
        strict_non_toxic_rideshare: bool,
        primary_prop_req_kg: f64,
        kick_prop_req_kg: f64,
        transfer_days: f64,
    ) -> CostBreakdown {
        estimate_cost_for_spec(
            self,
            spec,
            strict_non_toxic_rideshare,
            primary_prop_req_kg,
            kick_prop_req_kg,
            transfer_days,
        )
    }
}

const DAWN_B200_KICK: ChemicalKickSpec = ChemicalKickSpec {
    name: "Dawn B200",
    thrust_n: 200.0,
    isp_s: 285.0,
    dry_mass_kg: 12.5,
    hardware_rom_musd: 0.95,
    toxicity: PropellantToxicity::GreenStorable,
    propellant_cost_per_kg_musd: 0.0004,
};

const fn h(id: &'static str, name: &'static str, p: [f64; 7]) -> CotsEngineSpec {
    CotsEngineSpec {
        id,
        name,
        propulsion_kind: PropulsionKind::HallElectric,
        toxicity: PropellantToxicity::InertGas,
        unit_count: p[0] as u32,
        total_thrust_n: p[1],
        isp_s: p[2],
        ep_input_power_kw: p[3],
        thruster_mass_kg: p[4],
        ppu_fcu_mass_kg: p[5],
        hardware_rom_musd: p[6],
        propellant_cost_per_kg_musd: 0.0035,
        secondary_kick: None,
    }
}

const fn c(id: &'static str, name: &'static str, kt: Kt, p: [f64; 7]) -> CotsEngineSpec {
    CotsEngineSpec {
        id,
        name,
        propulsion_kind: kt.0,
        toxicity: kt.1,
        unit_count: p[0] as u32,
        total_thrust_n: p[1],
        isp_s: p[2],
        ep_input_power_kw: 0.0,
        thruster_mass_kg: p[3],
        ppu_fcu_mass_kg: p[4],
        hardware_rom_musd: p[5],
        propellant_cost_per_kg_musd: p[6],
        secondary_kick: None,
    }
}

type Kt = (PropulsionKind, PropellantToxicity);
const MT: Kt = (
    PropulsionKind::Monopropellant,
    PropellantToxicity::HypergolicToxic,
);
const MG: Kt = (
    PropulsionKind::Monopropellant,
    PropellantToxicity::GreenStorable,
);
const BG: Kt = (
    PropulsionKind::Bipropellant,
    PropellantToxicity::GreenStorable,
);
const BT: Kt = (
    PropulsionKind::Bipropellant,
    PropellantToxicity::HypergolicToxic,
);

const COTS_CATALOG: &[CotsEngineSpec] = &[
    h(
        "bht-600",
        "Busek BHT-600",
        [1.0, 0.039, 1_500.0, 0.60, 2.6, 3.5, 1.15],
    ),
    h(
        "spt-100",
        "Fakel SPT-100",
        [1.0, 0.083, 1_600.0, 1.35, 4.5, 6.5, 1.45],
    ),
    h(
        "pps-1350",
        "Safran PPS-1350",
        [1.0, 0.090, 1_660.0, 1.50, 5.3, 7.0, 2.10],
    ),
    h(
        "bht-1500",
        "Busek BHT-1500",
        [1.0, 0.101, 1_750.0, 1.50, 6.5, 7.2, 1.85],
    ),
    h(
        "2x-bht-1500",
        "2x BHT-1500",
        [2.0, 0.202, 1_750.0, 3.00, 13.0, 14.4, 3.50],
    ),
    h(
        "3x-bht-1500",
        "3x BHT-1500",
        [3.0, 0.303, 1_750.0, 4.50, 19.5, 21.6, 5.10],
    ),
    h(
        "bht-5000",
        "Busek BHT-5000",
        [1.0, 0.311, 2_009.0, 5.00, 12.5, 16.0, 3.80],
    ),
    h(
        "2x-bht-5000",
        "2x BHT-5000",
        [2.0, 0.622, 2_009.0, 10.0, 25.0, 32.0, 7.20],
    ),
    c(
        "mr-106l-4x",
        "MR-106L (4x22N)",
        MT,
        [4.0, 88.0, 230.0, 2.4, 4.0, 0.65, 0.0005],
    ),
    c(
        "ecaps-hpgp-4x",
        "ECAPS HPGP 4x22N",
        MG,
        [4.0, 88.0, 240.0, 2.8, 4.5, 0.85, 0.0008],
    ),
    c(
        "ecaps-hpgp-8x",
        "ECAPS HPGP 8x22N",
        MG,
        [8.0, 176.0, 240.0, 5.6, 7.5, 1.55, 0.0008],
    ),
    c(
        "dawn-b20-4x",
        "Dawn B20 (4x20N)",
        BG,
        [4.0, 80.0, 285.0, 4.4, 6.0, 0.75, 0.0004],
    ),
    c(
        "dawn-b200",
        "Dawn B200",
        BG,
        [1.0, 200.0, 285.0, 4.5, 8.0, 0.95, 0.0004],
    ),
    c(
        "leros-1c",
        "Nammo LEROS 1c",
        BT,
        [1.0, 458.0, 324.0, 5.0, 10.0, 2.40, 0.0007],
    ),
    c(
        "r-4d-11",
        "Aerojet R-4D-11",
        BT,
        [1.0, 490.0, 312.0, 3.8, 9.5, 2.20, 0.0007],
    ),
    c(
        "s400-15",
        "Ariane S400-15",
        BT,
        [1.0, 425.0, 321.0, 4.3, 9.5, 2.30, 0.0007],
    ),
    CotsEngineSpec {
        id: "bimodal-bht1500-b200",
        name: "2xBHT1500+B200",
        propulsion_kind: PropulsionKind::Bimodal,
        toxicity: PropellantToxicity::InertGas,
        unit_count: 2,
        total_thrust_n: 0.202,
        isp_s: 1_750.0,
        ep_input_power_kw: 3.00,
        thruster_mass_kg: 13.0,
        ppu_fcu_mass_kg: 14.4,
        hardware_rom_musd: 3.50,
        propellant_cost_per_kg_musd: 0.0035,
        secondary_kick: Some(DAWN_B200_KICK),
    },
];

/// Returns the full flight-proven COTS propulsion catalog (Hall EP, Green/Toxic chemical, Bimodal).
#[must_use]
pub fn cots_engine_catalog() -> &'static [CotsEngineSpec] {
    COTS_CATALOG
}

/// Looks up a [`CotsEngineSpec`] by `id`.
#[must_use]
pub fn find_cots_engine(id: &str) -> Option<&'static CotsEngineSpec> {
    COTS_CATALOG.iter().find(|spec| spec.id == id)
}
