//! Cost-driven 5-option COTS servicer shortlist catalog, optional robotic arm +
//! `HST` RSU gyroscope replacement mission kits, and rocket-equation sizing.

use sim_hst::HST_MASS_KG;
use sim_orbital::STANDARD_GRAVITY_G0_M_S2;

use crate::{
    ChemicalKickSpec, CostBreakdown, CotsEngineSpec, MissionProfileMode, ParametricServicerSpec,
    PropellantToxicity, PropulsionKind, RideshareCostModel, RideshareTier, ScenarioError,
    SolarArrayPointing, cots_rideshare_candidates, evaluate_solar_power_budget, find_cots_engine,
};
use sim_orbital::{BuiltinSolarSystem2026_2028, ForceModel};

use super::physics_math::{ideal_hohmann_dv_m_s, mission_err};

/// Extended 7-DoF robotic arm reach from the aft `SCM` collar to Aft Shroud Bay 2 (`m`).
pub const HST_BAY2_REACH_REQUIRED_M: f64 = 2.68;

/// Peak sunlit specific PV conversion chain efficiency (`cell * packing * thermal * shadow`).
const PV_CHAIN_EFFICIENCY: f64 = 0.295 * 0.88 * 0.85 * 0.92;
const SOLAR_IRRADIANCE_W_M2: f64 = 1_361.0;
const BUS_HOUSEKEEPING_W: f64 = 180.0;
const PROP_RESERVE_FACTOR: f64 = 1.12;
const SOLO_DISPOSAL_DV_M_S: f64 = 155.0;

/// Secondary `Nammo LEROS 1c` hypergolic chemical kick stage for bimodal `S5`.
pub const LEROS_1C_KICK: ChemicalKickSpec = ChemicalKickSpec {
    name: "Nammo LEROS 1c",
    thrust_n: 458.0,
    isp_s: 324.0,
    dry_mass_kg: 15.0,
    hardware_rom_musd: 2.40,
    toxicity: PropellantToxicity::HypergolicToxic,
    propellant_cost_per_kg_musd: 0.0007,
};

/// Optional robotic arm and `HST` Rate Sensor Unit (RSU) gyroscope replacement kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GyroBonusOption {
    /// Baseline reboost / life-extension servicer (`+0.0 kg`, `+$0.0M`, no robotic arm).
    None,
    /// Single RSU rescue restoring 3-gyro science ops (`+85.0 kg`, `+$4.80M`, `3.20 m` 7-DoF arm).
    SingleRsuRescue,
    /// SM4-equivalent 3-RSU refresh (6 new gyros, `+115.0 kg`, `+$6.80M`, `3.20 m` 7-DoF arm).
    FullThreeRsuRefresh,
}

impl GyroBonusOption {
    /// Short ASCII label for summary tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::SingleRsuRescue => "+1-RSU",
            Self::FullThreeRsuRefresh => "+3-RSU",
        }
    }

    /// Physical mass, reach, power, RSU count, and ROM cost delta for this kit.
    #[must_use]
    pub const fn summary(self) -> BonusGyroKitSummary {
        match self {
            Self::None => BonusGyroKitSummary {
                option: self,
                added_dry_mass_kg: 0.0,
                arm_reach_m: 0.0,
                arm_power_w: 0.0,
                rsu_count: 0,
                added_rom_musd: 0.0,
            },
            Self::SingleRsuRescue => BonusGyroKitSummary {
                option: self,
                added_dry_mass_kg: 85.0,
                arm_reach_m: 3.20,
                arm_power_w: 300.0,
                rsu_count: 1,
                added_rom_musd: 4.80,
            },
            Self::FullThreeRsuRefresh => BonusGyroKitSummary {
                option: self,
                added_dry_mass_kg: 115.0,
                arm_reach_m: 3.20,
                arm_power_w: 300.0,
                rsu_count: 3,
                added_rom_musd: 6.80,
            },
        }
    }
}

/// Hardware mass, geometric reach, power demand, and ROM summary for [`GyroBonusOption`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BonusGyroKitSummary {
    /// Selected gyroscope servicing kit option.
    pub option: GyroBonusOption,
    /// Added dry payload mass (`arm + RSU(s) + ORU carrier + wrist tools`, `kg`).
    pub added_dry_mass_kg: f64,
    /// Extended 7-DoF robotic manipulator reach from aft `SCM` collar (`m`).
    pub arm_reach_m: f64,
    /// Active robotic manipulation electrical power draw (`W`).
    pub arm_power_w: f64,
    /// Number of replacement Rate Sensor Units (`0`, `1`, or `3`).
    pub rsu_count: u32,
    /// Added hardware + integration ROM cost (`$M`).
    pub added_rom_musd: f64,
}

/// Five cost-optimized COTS `HST` servicer shortlist options across mission roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortlistCandidateId {
    /// `S1`: `Dawn B200` (`200 N`, `285 s`, `Green`, `DetachAndSelfDeorbit`) — lowest-cost fast chemical sprint.
    DawnB200Sprint,
    /// `S2`: `Nammo LEROS 1c` (`458 N`, `324 s`, `HypergolicToxic`, `DetachAndSelfDeorbit`) — lightest chemical rideshare.
    Leros1cSprint,
    /// `S3`: `2x Busek BHT-1500` (`0.202 N`, `1750 s`, `3.0 kW`, `14.9 m^2` PV, `StayAttachedStationKeep` 5 yr).
    DualBht1500StationKeep,
    /// `S4`: `1x Busek BHT-5000` (`0.311 N`, `2009 s`, `5.0 kW`, `23.9 m^2` PV, `StayAttachedStationKeep` 5 yr).
    Bht5000FastStationKeep,
    /// `S5`: `2x BHT-1500 + Nammo LEROS 1c` (`StayAttachedWithControlledDeorbit` 5 yr + `158 m/s` ocean deorbit).
    BimodalEpLerosControlledDeorbit,
}

impl ShortlistCandidateId {
    /// All 5 shortlisted candidates in canonical S1..S5 order.
    #[must_use]
    pub const fn all() -> [Self; 5] {
        [
            Self::DawnB200Sprint,
            Self::Leros1cSprint,
            Self::DualBht1500StationKeep,
            Self::Bht5000FastStationKeep,
            Self::BimodalEpLerosControlledDeorbit,
        ]
    }

    /// Short tabular identifier (`S1`..`S5`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DawnB200Sprint => "S1",
            Self::Leros1cSprint => "S2",
            Self::DualBht1500StationKeep => "S3",
            Self::Bht5000FastStationKeep => "S4",
            Self::BimodalEpLerosControlledDeorbit => "S5",
        }
    }

    /// Human-readable candidate label for tables.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DawnB200Sprint => "S1 Dawn B200",
            Self::Leros1cSprint => "S2 LEROS 1c",
            Self::DualBht1500StationKeep => "S3 2xBHT-1500",
            Self::Bht5000FastStationKeep => "S4 BHT-5000",
            Self::BimodalEpLerosControlledDeorbit => "S5 2x1500+LEROS1c",
        }
    }

    /// Assigned post-reboost end-of-life [`MissionProfileMode`].
    #[must_use]
    pub const fn mission_mode(self) -> MissionProfileMode {
        match self {
            Self::DawnB200Sprint | Self::Leros1cSprint => MissionProfileMode::DetachAndSelfDeorbit,
            Self::DualBht1500StationKeep | Self::Bht5000FastStationKeep => {
                MissionProfileMode::StayAttachedStationKeep
            }
            Self::BimodalEpLerosControlledDeorbit => {
                MissionProfileMode::StayAttachedWithControlledDeorbit
            }
        }
    }
}

/// Configuration for running a full 6-DoF shortlist mission.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortlistMissionConfig {
    /// Selected shortlist servicer option (`S1`..`S5`).
    pub candidate_id: ShortlistCandidateId,
    /// Optional robotic arm + RSU gyroscope servicing kit.
    pub gyro_bonus: GyroBonusOption,
    /// Target circularized reboost altitude above WGS84 equatorial radius (`m`).
    pub target_altitude_m: f64,
    /// Structural proper acceleration cap while mated to `HST` (`m/s^2`).
    pub max_docked_accel_m_s2: f64,
    /// Maximum allowable coupled reboost duration (`days`).
    pub max_reboost_days: f64,
    /// Post-reboost attached station-keeping support duration (`years`).
    pub post_reboost_years: f64,
}

impl Default for ShortlistMissionConfig {
    fn default() -> Self {
        Self {
            candidate_id: ShortlistCandidateId::DawnB200Sprint,
            gyro_bonus: GyroBonusOption::None,
            target_altitude_m: 600_000.0,
            max_docked_accel_m_s2: 0.25,
            max_reboost_days: 180.0,
            post_reboost_years: 5.0,
        }
    }
}

/// Sized shortlist servicer vehicle, engine metadata, bonus kit, and ROM cost breakdown.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortlistServicerBuild {
    /// Sized [`ParametricServicerSpec`] ready for 6-DoF propagation.
    pub spec: ParametricServicerSpec,
    /// Underlying [`CotsEngineSpec`] (with [`LEROS_1C_KICK`] for `S5`).
    pub engine: CotsEngineSpec,
    /// Assigned end-of-life [`MissionProfileMode`].
    pub mission_mode: MissionProfileMode,
    /// Bonus robotic gyroscope replacement kit summary.
    pub bonus_kit: BonusGyroKitSummary,
    /// Classified 28.5-degree rideshare port tier.
    pub rideshare_tier: RideshareTier,
    /// Mission ROM breakdown (`$M`) including bonus hardware and updated launch tier.
    pub cost_breakdown: CostBreakdown,
    /// Instantaneous sunlit PV electrical margin above `180 W` bus + active arm draw (`W`).
    pub peak_arm_power_margin_w: f64,
}

/// Validates mission configuration and constructs a rocket-equation-sized shortlist servicer.
pub fn build_shortlist_spec(
    config: &ShortlistMissionConfig,
) -> Result<ShortlistServicerBuild, ScenarioError> {
    validate_shortlist_config(config)?;
    let solar = BuiltinSolarSystem2026_2028::load_verified()?;
    let force_model = ForceModel::standard_solar_system(solar.constants.clone())?;
    build_shortlist_spec_with_solar(config, &solar, &force_model)
}

pub(super) fn build_shortlist_spec_with_solar(
    config: &ShortlistMissionConfig,
    solar: &BuiltinSolarSystem2026_2028,
    force_model: &ForceModel,
) -> Result<ShortlistServicerBuild, ScenarioError> {
    let engine = resolve_shortlist_engine(config.candidate_id)?;
    let mode = config.candidate_id.mission_mode();
    let bonus_kit = config.gyro_bonus.summary();
    let pv_area = baseline_pv_area_m2(config.candidate_id, &engine, mode);
    let policy = if engine.propulsion_kind.uses_electric_primary() {
        crate::EclipseThrustPolicy::SunlitOnly
    } else {
        crate::EclipseThrustPolicy::Continuous
    };

    let (spec, pri_req, kick_req) =
        size_spec_with_bonus(config, &engine, mode, bonus_kit, pv_area, policy);
    let power_budget =
        evaluate_solar_power_budget(&spec, config.target_altitude_m, solar, force_model)?;
    let sunlit_peak_w = pv_area * SOLAR_IRRADIANCE_W_M2 * PV_CHAIN_EFFICIENCY;
    let peak_arm_power_margin_w = sunlit_peak_w - (BUS_HOUSEKEEPING_W + bonus_kit.arm_power_w);
    if bonus_kit.arm_power_w > 0.0
        && (peak_arm_power_margin_w < 0.0
            || power_budget.orbit_avg_array_power_w + 180.0 < bonus_kit.arm_power_w)
    {
        return Err(mission_err(&format!(
            "{} fails 300 W robotic arm power margin (sunlit margin {:.1} W)",
            config.candidate_id.label(),
            peak_arm_power_margin_w
        )));
    }

    let est_days = estimated_transfer_days(config.candidate_id);
    let cost_breakdown =
        compute_shortlist_cost(&spec, &engine, bonus_kit, pri_req, kick_req, est_days);
    Ok(ShortlistServicerBuild {
        spec,
        engine,
        mission_mode: mode,
        bonus_kit,
        rideshare_tier: cost_breakdown.rideshare_tier,
        cost_breakdown,
        peak_arm_power_margin_w,
    })
}

pub(super) fn compute_shortlist_cost(
    spec: &ParametricServicerSpec,
    engine: &CotsEngineSpec,
    bonus_kit: BonusGyroKitSummary,
    primary_prop_kg: f64,
    kick_prop_kg: f64,
    transfer_days: f64,
) -> CostBreakdown {
    let kick_cost = engine
        .secondary_kick
        .map_or(0.0, |k| k.propellant_cost_per_kg_musd);
    RideshareCostModel::default().estimate(
        spec.launch_wet_mass_kg(),
        engine.combined_toxicity(),
        false,
        spec.solar_array_area_m2,
        engine.total_hardware_rom_musd() + bonus_kit.added_rom_musd,
        primary_prop_kg,
        engine.propellant_cost_per_kg_musd,
        kick_prop_kg,
        kick_cost,
        transfer_days,
    )
}

fn validate_shortlist_config(config: &ShortlistMissionConfig) -> Result<(), ScenarioError> {
    if !config.target_altitude_m.is_finite() || config.target_altitude_m < 500_000.0 {
        return Err(mission_err(
            "target_altitude_m must be finite and >= 500 km",
        ));
    }
    if !config.max_docked_accel_m_s2.is_finite()
        || config.max_docked_accel_m_s2 <= 0.0
        || config.max_docked_accel_m_s2 > 1.0
    {
        return Err(mission_err(
            "max_docked_accel_m_s2 must be finite and in (0.0, 1.0] m/s^2",
        ));
    }
    if !config.max_reboost_days.is_finite() || config.max_reboost_days <= 0.0 {
        return Err(mission_err("max_reboost_days must be finite and positive"));
    }
    if !config.post_reboost_years.is_finite() || config.post_reboost_years < 0.0 {
        return Err(mission_err("post_reboost_years must be finite and >= 0"));
    }
    Ok(())
}

fn resolve_shortlist_engine(id: ShortlistCandidateId) -> Result<CotsEngineSpec, ScenarioError> {
    let cots_id = match id {
        ShortlistCandidateId::DawnB200Sprint => "dawn-b200",
        ShortlistCandidateId::Leros1cSprint => "leros-1c",
        ShortlistCandidateId::DualBht1500StationKeep
        | ShortlistCandidateId::BimodalEpLerosControlledDeorbit => "2x-bht-1500",
        ShortlistCandidateId::Bht5000FastStationKeep => "bht-5000",
    };
    let base = find_cots_engine(cots_id)
        .copied()
        .ok_or_else(|| mission_err(&format!("missing baseline COTS engine `{cots_id}`")))?;
    if id == ShortlistCandidateId::BimodalEpLerosControlledDeorbit {
        Ok(CotsEngineSpec {
            id: "bimodal-bht1500-leros1c",
            name: "2xBHT1500+LEROS1c",
            propulsion_kind: PropulsionKind::Bimodal,
            secondary_kick: Some(LEROS_1C_KICK),
            ..base
        })
    } else {
        Ok(base)
    }
}

fn baseline_pv_area_m2(
    id: ShortlistCandidateId,
    engine: &CotsEngineSpec,
    mode: MissionProfileMode,
) -> f64 {
    let candidates = cots_rideshare_candidates(mode);
    if let Some(found) = candidates.iter().find(|s| s.name == engine.name) {
        return found.solar_array_area_m2;
    }
    if id == ShortlistCandidateId::BimodalEpLerosControlledDeorbit
        || engine.propulsion_kind.uses_electric_primary()
    {
        let p_bus_ep = (engine.ep_input_power_kw * 1_000.0) / 0.91;
        (((180.0 * 1.15 + p_bus_ep * 0.63) / 172.0) * 1.12).max(4.2)
    } else {
        2.0
    }
}

fn size_spec_with_bonus(
    config: &ShortlistMissionConfig,
    engine: &CotsEngineSpec,
    mode: MissionProfileMode,
    bonus_kit: BonusGyroKitSummary,
    pv_area: f64,
    policy: crate::EclipseThrustPolicy,
) -> (ParametricServicerSpec, f64, f64) {
    let mut pri_kg = 40.0_f64;
    let mut kick_kg = 0.0_f64;
    let mut pri_req = 0.0_f64;
    let mut kick_req = 0.0_f64;
    for _ in 0..6_u32 {
        let mut trial = ParametricServicerSpec::from_cots(
            engine,
            pri_kg,
            kick_kg,
            pv_area,
            SolarArrayPointing::TwoAxisSunTracking,
            policy,
            config.max_docked_accel_m_s2,
        );
        trial.bus_dry_mass_kg += bonus_kit.added_dry_mass_kg;
        let (p_r, k_r) = estimate_prop_needs(&trial, engine, mode, config);
        pri_req = p_r;
        kick_req = k_r;
        pri_kg = (p_r * PROP_RESERVE_FACTOR).max(10.0);
        kick_kg = if engine.secondary_kick.is_some() {
            (k_r * PROP_RESERVE_FACTOR).max(10.0)
        } else {
            0.0
        };
    }
    let mut final_spec = ParametricServicerSpec::from_cots(
        engine,
        pri_kg,
        kick_kg,
        pv_area,
        SolarArrayPointing::TwoAxisSunTracking,
        policy,
        config.max_docked_accel_m_s2,
    );
    final_spec.name = config.candidate_id.label().to_owned();
    final_spec.bus_dry_mass_kg += bonus_kit.added_dry_mass_kg;
    if config.candidate_id == ShortlistCandidateId::BimodalEpLerosControlledDeorbit {
        final_spec.cots_engine_id = None;
    }
    (final_spec, pri_req, kick_req)
}

fn estimate_prop_needs(
    spec: &ParametricServicerSpec,
    engine: &CotsEngineSpec,
    mode: MissionProfileMode,
    config: &ShortlistMissionConfig,
) -> (f64, f64) {
    let dry = spec.total_dry_mass_kg();
    let v_e_pri = engine.isp_s * STANDARD_GRAVITY_G0_M_S2;
    let ideal_dv = ideal_hohmann_dv_m_s(468_534.0, config.target_altitude_m);
    let reboost_dv = if engine.propulsion_kind.uses_electric_primary() {
        ideal_dv * 1.09
    } else {
        ideal_dv * 1.02
    };
    let coupled_dv = reboost_dv + mode.station_keeping_dv_m_s(config.post_reboost_years);
    let (coupled_deorbit, base_disp_dv) = mode.controlled_deorbit_spec(SOLO_DISPOSAL_DV_M_S);
    let disp_dv = if coupled_deorbit {
        base_disp_dv.max(170.0)
    } else {
        base_disp_dv
    };
    let v_e_kick = engine
        .secondary_kick
        .map_or(v_e_pri, |k| k.isp_s * STANDARD_GRAVITY_G0_M_S2);
    let m_serv_pre_disp = if disp_dv <= 0.0 {
        dry
    } else if coupled_deorbit {
        (HST_MASS_KG + dry) * libm::exp(disp_dv / v_e_kick) - HST_MASS_KG
    } else {
        dry * libm::exp(disp_dv / v_e_kick)
    };
    let disp_prop = m_serv_pre_disp - dry;
    let m_stack_mate = (HST_MASS_KG + m_serv_pre_disp) * libm::exp(coupled_dv / v_e_pri);
    let coupled_prop = m_stack_mate - (HST_MASS_KG + m_serv_pre_disp);
    let m_serv_mate = m_stack_mate - HST_MASS_KG;
    let rdv_prop =
        if engine.propulsion_kind.uses_electric_primary() && engine.secondary_kick.is_none() {
            let rcs_ve = 220.0 * STANDARD_GRAVITY_G0_M_S2;
            let rcs_dv = spec.solo_rendezvous_dv_m_s.min(40.0);
            let ep_dv = (spec.solo_rendezvous_dv_m_s - rcs_dv).max(0.0);
            let m_after_ep = m_serv_mate * libm::exp(rcs_dv / rcs_ve);
            m_after_ep * libm::exp(ep_dv / v_e_pri) - m_serv_mate
        } else {
            m_serv_mate * (libm::exp(spec.solo_rendezvous_dv_m_s / v_e_kick) - 1.0)
        };
    if engine.secondary_kick.is_some() {
        (coupled_prop, rdv_prop + disp_prop)
    } else {
        (rdv_prop + coupled_prop + disp_prop, 0.0)
    }
}

const fn estimated_transfer_days(id: ShortlistCandidateId) -> f64 {
    match id {
        ShortlistCandidateId::DawnB200Sprint | ShortlistCandidateId::Leros1cSprint => 0.10,
        ShortlistCandidateId::DualBht1500StationKeep
        | ShortlistCandidateId::BimodalEpLerosControlledDeorbit => 60.0,
        ShortlistCandidateId::Bht5000FastStationKeep => 36.0,
    }
}
