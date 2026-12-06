//! Airframe, propeller, induction/carburetor, pitot-static, and windshield icing physics.

use sim_atmosphere::{AtmosphereSample, PrecipitationKind};

use crate::{Block, BlockError, TICKS_PER_SECOND, TickSpan};

const BLOCK_NAME: &str = "icing";
const FREEZING_K: f64 = 273.15;
const CP_DRY_AIR: f64 = 1_005.0;

/// Operator anti-ice and de-ice system switches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AntiIceControls {
    /// Electrically heated pitot mast & total-pressure probe.
    pub pitot_heat: bool,
    /// Hot exhaust-muff carburetor / induction alternate air.
    pub carb_heat: bool,
    /// Wing/tail leading-edge pneumatic boot or TKS weeping de-ice.
    pub airframe_deice: bool,
    /// Propeller blade electro-thermal de-ice.
    pub prop_deice: bool,
    /// Heated cockpit windshield anti-ice.
    pub windshield_heat: bool,
}

impl AntiIceControls {
    /// Returns `true` if the three primary aircraft ice protection switches are all enabled.
    #[must_use]
    pub const fn any_primary_on(self) -> bool {
        self.pitot_heat || self.carb_heat || self.airframe_deice
    }

    /// Toggles `pitot_heat`, `carb_heat`, `airframe_deice`, `prop_deice`, and `windshield_heat`.
    #[must_use]
    pub const fn all(enabled: bool) -> Self {
        Self {
            pitot_heat: enabled,
            carb_heat: enabled,
            airframe_deice: enabled,
            prop_deice: enabled,
            windshield_heat: enabled,
        }
    }
}

/// Physical airframe geometry used for supercooled droplet impingement calculation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IcingConfig {
    /// Stepping period on the master clock.
    pub period: TickSpan,
    /// Exposed leading-edge frontal collection area, `m²`.
    pub collection_area_m2: f64,
    /// Ice density used to convert accreted mass into leading-edge thickness, `kg/m³`.
    pub ice_density_kg_m3: f64,
}

impl Default for IcingConfig {
    fn default() -> Self {
        Self {
            period: TickSpan::from_ticks(TICKS_PER_SECOND / 30),
            collection_area_m2: 1.15,
            ice_density_kg_m3: 890.0,
        }
    }
}

/// Per-step flight & ambient inputs to [`IcingBlock`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IcingInput {
    /// Local atmosphere sample (OAT, LWC, MVD, RH, precip kind).
    pub sample: AtmosphereSample,
    /// True airspeed magnitude, m/s.
    pub true_airspeed_m_s: f64,
    /// Commanded engine throttle (`0..=1`).
    pub throttle_norm: f64,
    /// Operator anti-ice switch states.
    pub anti_ice: AntiIceControls,
}

/// Cumulative aerodynamic, propulsion, sensor, and visual effects of ice accretion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IcingEffects {
    /// Total accreted airframe ice mass, kg.
    pub wing_ice_mass_kg: f64,
    /// Leading-edge ice thickness, mm.
    pub wing_ice_thickness_mm: f64,
    /// Parasitic drag multiplier (`>= 1.0`).
    pub drag_multiplier: f64,
    /// Wing lift curve multiplier (`<= 1.0`).
    pub lift_multiplier: f64,
    /// Critical stall angle-of-attack scale (`<= 1.0`).
    pub stall_alpha_scale: f64,
    /// Propeller thrust / efficiency scale (`<= 1.0`).
    pub prop_efficiency_scale: f64,
    /// Carburetor venturi ice blockage (`0..=1`).
    pub carb_ice_fraction: f64,
    /// Net induction power multiplier (`<= 1.0`, includes carb heat intake density penalty).
    pub carb_power_scale: f64,
    /// Pitot total-pressure blockage (`0..=1`).
    pub pitot_blockage: f64,
    /// Static port blockage (`0..=1`).
    pub static_blockage: f64,
    /// Crystalline perimeter windshield rime frost obscuration (`0..=1`).
    pub windshield_frost: f32,
    /// Glossy wavy supercooled large-droplet (`SLD`) freezing-rain windshield glaze (`0..=1`).
    pub windshield_glaze: f32,
}

impl Default for IcingEffects {
    fn default() -> Self {
        Self::NONE
    }
}

impl IcingEffects {
    /// Clean, ice-free airframe state.
    pub const NONE: Self = Self {
        wing_ice_mass_kg: 0.0,
        wing_ice_thickness_mm: 0.0,
        drag_multiplier: 1.0,
        lift_multiplier: 1.0,
        stall_alpha_scale: 1.0,
        prop_efficiency_scale: 1.0,
        carb_ice_fraction: 0.0,
        carb_power_scale: 1.0,
        pitot_blockage: 0.0,
        static_blockage: 0.0,
        windshield_frost: 0.0,
        windshield_glaze: 0.0,
    };

    /// Returns `true` when the airframe, prop, carburetor, pitot-static, and windshield are clean.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.wing_ice_mass_kg <= 1.0e-5
            && self.carb_ice_fraction <= 1.0e-5
            && self.pitot_blockage <= 1.0e-5
            && self.static_blockage <= 1.0e-5
            && self.windshield_frost <= 1.0e-5
            && self.windshield_glaze <= 1.0e-5
            && (self.carb_power_scale - 1.0).abs() <= 1.0e-5
    }
}

/// Pre-accreted ice & sensor-blockage seed used to inspect failure states directly from launch.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IcingSeed {
    /// Initial leading-edge ice thickness, mm (`0..=60`).
    pub wing_ice_thickness_mm: f64,
    /// Initial normalized propeller blade ice (`0..=1`).
    pub prop_ice_norm: f64,
    /// Initial carburetor venturi ice fraction (`0..=1`).
    pub carb_ice_fraction: f64,
    /// Initial pitot total-pressure port blockage (`0..=1`).
    pub pitot_blockage: f64,
    /// Initial static pressure port blockage (`0..=1`).
    pub static_blockage: f64,
    /// Initial cockpit windshield rime frost obscuration (`0..=1`).
    pub windshield_frost: f64,
    /// Initial cockpit windshield SLD freezing-rain glaze sheet (`0..=1`).
    pub windshield_glaze: f64,
}

/// Complete serializable snapshot of [`IcingBlock`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IcingSnapshot {
    wing_ice_mass_kg: f64,
    prop_ice_norm: f64,
    carb_ice_fraction: f64,
    pitot_blockage: f64,
    static_blockage: f64,
    windshield_frost: f64,
    windshield_glaze: f64,
    output: IcingEffects,
}

impl IcingSnapshot {
    const CLEAN: Self = Self {
        wing_ice_mass_kg: 0.0,
        prop_ice_norm: 0.0,
        carb_ice_fraction: 0.0,
        pitot_blockage: 0.0,
        static_blockage: 0.0,
        windshield_frost: 0.0,
        windshield_glaze: 0.0,
        output: IcingEffects::NONE,
    };
}

/// Stateful airframe/prop/carburetor/pitot icing accumulator implementing [`Block`].
#[derive(Debug, Clone)]
pub struct IcingBlock {
    config: IcingConfig,
    state: IcingSnapshot,
}

impl IcingBlock {
    /// Creates a clean, un-iced [`IcingBlock`].
    #[must_use]
    pub const fn new(config: IcingConfig) -> Self {
        Self {
            config,
            state: IcingSnapshot::CLEAN,
        }
    }

    /// Creates an [`IcingBlock`] pre-seeded with `seed` so aerodynamic and sensor failures take
    /// effect from tick zero.
    #[must_use]
    pub fn with_seed(config: IcingConfig, seed: IcingSeed) -> Self {
        let mut block = Self::new(config);
        block.apply_seed(seed);
        block
    }

    /// Applies `seed` immediately to internal accumulators and derived [`IcingEffects`].
    pub fn apply_seed(&mut self, seed: IcingSeed) {
        let thickness_mm = seed.wing_ice_thickness_mm.clamp(0.0, 60.0);
        let mass_kg = (thickness_mm / 1_000.0)
            * self.config.collection_area_m2
            * self.config.ice_density_kg_m3;
        self.state.wing_ice_mass_kg = mass_kg.clamp(0.0, 95.0);
        self.state.prop_ice_norm = seed.prop_ice_norm.clamp(0.0, 1.0);
        self.state.carb_ice_fraction = seed.carb_ice_fraction.clamp(0.0, 1.0);
        self.state.pitot_blockage = seed.pitot_blockage.clamp(0.0, 1.0);
        self.state.static_blockage = seed.static_blockage.clamp(0.0, 1.0);
        self.state.windshield_frost = seed.windshield_frost.clamp(0.0, 1.0);
        self.state.windshield_glaze = seed.windshield_glaze.clamp(0.0, 1.0);
        self.state.output = compute_effects(&self.state, self.config, false);
    }

    /// Resets all accumulated ice fractions to zero.
    pub fn reset(&mut self) {
        self.state = IcingSnapshot::CLEAN;
    }
}

impl Block for IcingBlock {
    type Input = IcingInput;
    type Output = IcingEffects;
    type Snapshot = IcingSnapshot;

    fn period(&self) -> TickSpan {
        self.config.period
    }

    fn step(&mut self, input: &IcingInput) -> Result<(), BlockError> {
        let dt = self.config.period.as_seconds();
        if dt <= 0.0 {
            return Err(BlockError::InputOutOfRange {
                block: BLOCK_NAME,
                input: "period",
                detail: "period must be positive".to_owned(),
            });
        }
        let v = input.true_airspeed_m_s.max(0.0);
        // Ram-air aerodynamic recovery heating (~0.85 * V^2 / (2 * Cp)).
        let ram_k = 0.85 * (v * v) / (2.0 * CP_DRY_AIR);
        let t_tot_c = (input.sample.temperature_k + ram_k) - FREEZING_K;
        let wx = &input.sample.weather;
        let precip_lwc = match wx.precip_kind {
            PrecipitationKind::FreezingRain | PrecipitationKind::FreezingDrizzle => {
                (wx.precip_rate_mm_h * 0.000_08).min(0.001_2)
            }
            _ => 0.0,
        };
        let total_lwc = (wx.liquid_water_content_kg_m3 + precip_lwc).max(0.0);
        let mvd_um = if wx.median_volumetric_diameter_um > 0.0 {
            wx.median_volumetric_diameter_um
        } else if wx.precip_kind.is_freezing_liquid() {
            65.0
        } else {
            20.0
        };
        step_airframe_and_prop_ice(
            &mut self.state,
            self.config,
            (t_tot_c, total_lwc, mvd_um, v, dt),
            input.anti_ice,
        );
        step_pitot_static_windshield(
            &mut self.state,
            t_tot_c,
            total_lwc,
            mvd_um,
            wx.precip_kind.is_freezing_liquid(),
            v,
            dt,
            input.anti_ice,
        );
        step_carb_icing(
            &mut self.state,
            input.sample.temperature_k - FREEZING_K,
            wx.relative_humidity,
            input.throttle_norm,
            dt,
            input.anti_ice.carb_heat,
        );
        self.state.output = compute_effects(&self.state, self.config, input.anti_ice.carb_heat);
        Ok(())
    }

    fn output(&self) -> IcingEffects {
        self.state.output
    }

    fn snapshot(&self) -> IcingSnapshot {
        self.state
    }

    fn restore(&mut self, snapshot: &IcingSnapshot) {
        self.state = *snapshot;
    }
}

fn compute_effects(state: &IcingSnapshot, config: IcingConfig, carb_heat: bool) -> IcingEffects {
    let denom = (config.collection_area_m2 * config.ice_density_kg_m3).max(1.0e-6);
    let thickness_mm = (state.wing_ice_mass_kg / denom) * 1_000.0;
    let ice_norm = (thickness_mm / 35.0).clamp(0.0, 1.5);
    let carb_penalty = if carb_heat { 0.93 } else { 1.0 };
    let carb_power_scale = (carb_penalty * (1.0 - 0.55 * state.carb_ice_fraction)).clamp(0.25, 1.0);
    IcingEffects {
        wing_ice_mass_kg: state.wing_ice_mass_kg,
        wing_ice_thickness_mm: thickness_mm,
        drag_multiplier: 1.0 + 0.65 * ice_norm,
        lift_multiplier: (1.0 - 0.22 * ice_norm).clamp(0.65, 1.0),
        stall_alpha_scale: (1.0 - 0.30 * ice_norm).clamp(0.55, 1.0),
        prop_efficiency_scale: (1.0 - 0.28 * state.prop_ice_norm).clamp(0.55, 1.0),
        carb_ice_fraction: state.carb_ice_fraction,
        carb_power_scale,
        pitot_blockage: state.pitot_blockage,
        static_blockage: state.static_blockage,
        windshield_frost: state.windshield_frost as f32,
        windshield_glaze: state.windshield_glaze as f32,
    }
}

fn step_airframe_and_prop_ice(
    state: &mut IcingSnapshot,
    config: IcingConfig,
    (t_tot_c, total_lwc, mvd_um, v, dt): (f64, f64, f64, f64, f64),
    anti_ice: AntiIceControls,
) {
    let mvd_factor = (mvd_um / 20.0).clamp(0.35, 1.8);
    let collection_eff = (0.45 * mvd_factor).clamp(0.15, 0.85);
    let freezing_flux = if t_tot_c < -0.2 && total_lwc > 1.0e-6 {
        let subcooling = ((-t_tot_c) / 8.0).clamp(0.1, 1.0);
        total_lwc * v.max(5.0) * config.collection_area_m2 * collection_eff * subcooling
    } else {
        0.0
    };
    if t_tot_c > 0.5 {
        let melt = (0.045 * (t_tot_c - 0.5) * dt).min(state.wing_ice_mass_kg);
        state.wing_ice_mass_kg = (state.wing_ice_mass_kg - melt).max(0.0);
        state.prop_ice_norm = (state.prop_ice_norm - 0.06 * t_tot_c * dt).max(0.0);
    } else {
        state.wing_ice_mass_kg = (state.wing_ice_mass_kg + freezing_flux * dt).clamp(0.0, 95.0);
        state.prop_ice_norm = (state.prop_ice_norm + freezing_flux * 0.04 * dt).clamp(0.0, 1.0);
    }
    if anti_ice.airframe_deice {
        state.wing_ice_mass_kg = (state.wing_ice_mass_kg - 2.2 * dt).max(0.0);
    }
    if anti_ice.prop_deice || anti_ice.airframe_deice {
        state.prop_ice_norm = (state.prop_ice_norm - 0.28 * dt).max(0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn step_pitot_static_windshield(
    state: &mut IcingSnapshot,
    t_tot_c: f64,
    total_lwc: f64,
    mvd_um: f64,
    freezing_precip: bool,
    airspeed_m_s: f64,
    dt: f64,
    anti_ice: AntiIceControls,
) {
    let icing_active = t_tot_c < -0.2 && total_lwc > 5.0e-5;
    let pitot_rate = if icing_active {
        (total_lwc * airspeed_m_s.max(5.0) * 1.4).min(0.08)
    } else {
        0.0
    };
    if anti_ice.pitot_heat || t_tot_c > 1.0 {
        state.pitot_blockage = (state.pitot_blockage - 0.35 * dt).max(0.0);
        state.static_blockage = (state.static_blockage - 0.30 * dt).max(0.0);
    } else {
        state.pitot_blockage = (state.pitot_blockage + pitot_rate * dt).clamp(0.0, 1.0);
        state.static_blockage = (state.static_blockage + 0.45 * pitot_rate * dt).clamp(0.0, 1.0);
    }
    if anti_ice.windshield_heat || anti_ice.airframe_deice || t_tot_c > 1.0 {
        state.windshield_frost = (state.windshield_frost - 0.25 * dt).max(0.0);
        state.windshield_glaze = (state.windshield_glaze - 0.20 * dt).max(0.0);
    } else if icing_active {
        let glaze_share = if freezing_precip || mvd_um >= 35.0 {
            1.0
        } else {
            0.25
        };
        state.windshield_frost = (state.windshield_frost
            + (0.65 - 0.30 * glaze_share) * pitot_rate * dt)
            .clamp(0.0, 1.0);
        state.windshield_glaze =
            (state.windshield_glaze + 1.15 * glaze_share * pitot_rate * dt).clamp(0.0, 1.0);
    }
}

fn step_carb_icing(
    state: &mut IcingSnapshot,
    oat_c: f64,
    rh: f64,
    throttle_norm: f64,
    dt: f64,
    carb_heat: bool,
) {
    if carb_heat {
        state.carb_ice_fraction = (state.carb_ice_fraction - 0.14 * dt).max(0.0);
        return;
    }
    // Classic carburetor venturi adiabatic cooling drops intake ~15 C at low throttle.
    if (-5.0..=22.0).contains(&oat_c) && rh >= 0.55 {
        let low_throttle = (1.15 - throttle_norm.clamp(0.0, 1.0)).clamp(0.15, 1.0);
        let humid = ((rh - 0.50) / 0.50).clamp(0.0, 1.0);
        let temp_bell = 1.0 - ((oat_c - 8.5).abs() / 15.0).clamp(0.0, 1.0);
        let rate = 0.012 * low_throttle * humid * temp_bell;
        state.carb_ice_fraction = (state.carb_ice_fraction + rate * dt).clamp(0.0, 1.0);
    } else {
        state.carb_ice_fraction = (state.carb_ice_fraction - 0.01 * dt).max(0.0);
    }
}
