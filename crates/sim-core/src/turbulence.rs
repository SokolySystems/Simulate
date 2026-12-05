//! Deterministic MIL-HDBK-1797 Dryden atmospheric turbulence [`Block`].
//!
//! Computes only the stochastic zero-mean Dryden velocity and angular-rate
//! fluctuations driven by [`WeatherState::turbulence_edr`], leaving deterministic
//! mean wind and discrete [`WeatherState::gust_ned_m_s`] outside so callers
//! compose total air-relative flow without double-counting.

use glam::DVec3;
use sim_atmosphere::WeatherState;

use crate::{Block, BlockError, TICKS_PER_SECOND, TickSpan};

#[cfg(test)]
mod tests;

const FEET_TO_M: f64 = 0.304_8;
const MIN_AIRSPEED_M_S: f64 = 0.5;
const MIN_ALT_AGL_M: f64 = 3.0;
const LOW_ALT_TOP_M: f64 = 304.8;
const MED_ALT_START_M: f64 = 609.6;
const HIGH_ALT_SCALE_M: f64 = 533.4;

/// Configuration for a deterministic [`TurbulenceBlock`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurbulenceConfig {
    /// Block update period.
    pub period: TickSpan,
    /// Deterministic SplitMix64 seed.
    pub seed: u64,
    /// Aircraft wingspan in metres (used for angular-rate roll/yaw filtering).
    pub wingspan_m: f64,
}

impl Default for TurbulenceConfig {
    fn default() -> Self {
        Self {
            period: TickSpan::from_ticks(TICKS_PER_SECOND / 100),
            seed: 0x5455_5242_554C_454E,
            wingspan_m: 11.0,
        }
    }
}

/// Inputs read on each [`TurbulenceBlock`] step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurbulenceInput {
    /// True airspeed magnitude in m/s.
    pub airspeed_m_s: f64,
    /// Height above ground level in metres (clamped below 3 m).
    pub altitude_agl_m: f64,
    /// Sampled atmospheric weather state (uses `turbulence_edr`).
    pub weather: WeatherState,
}

/// Zero-mean stochastic Dryden turbulence output in body axes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TurbulenceOutput {
    /// Body-axis translational turbulence velocity `(u_g, v_g, w_g)` in m/s.
    pub gust_body_m_s: DVec3,
    /// Body-axis angular gust rates `(p_g, q_g, r_g)` in rad/s.
    pub angular_rate_rad_s: DVec3,
}

/// Exact internal state snapshot of [`TurbulenceBlock`].
#[derive(Debug, Clone, PartialEq)]
pub struct TurbulenceSnapshot {
    rng_state: u64,
    u_state: f64,
    v_state: [f64; 2],
    w_state: [f64; 2],
    p_state: f64,
    last: TurbulenceOutput,
}

/// Discrete-time MIL-HDBK-1797 Dryden atmospheric turbulence [`Block`].
#[derive(Debug, Clone)]
pub struct TurbulenceBlock {
    config: TurbulenceConfig,
    rng_state: u64,
    u_state: f64,
    v_state: [f64; 2],
    w_state: [f64; 2],
    p_state: f64,
    last: TurbulenceOutput,
}

impl TurbulenceBlock {
    /// Creates a new deterministic Dryden turbulence block.
    pub fn new(config: TurbulenceConfig) -> Result<Self, BlockError> {
        if config.period.ticks() == 0 {
            return Err(BlockError::InputOutOfRange {
                block: "turbulence",
                input: "period",
                detail: "period must be nonzero".into(),
            });
        }
        if !config.wingspan_m.is_finite() || config.wingspan_m <= 0.0 {
            return Err(BlockError::InputOutOfRange {
                block: "turbulence",
                input: "wingspan_m",
                detail: "wingspan must be finite and positive".into(),
            });
        }
        Ok(Self {
            config,
            rng_state: config.seed ^ 0x9E37_79B9_7F4A_7C15,
            u_state: 0.0,
            v_state: [0.0; 2],
            w_state: [0.0; 2],
            p_state: 0.0,
            last: TurbulenceOutput::default(),
        })
    }

    fn next_normal(&mut self) -> f64 {
        let u1 = next_unit(&mut self.rng_state).max(1.0e-15);
        let u2 = next_unit(&mut self.rng_state);
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

fn next_unit(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64) / ((1_u64 << 53) as f64)
}

fn dryden_scales(altitude_agl_m: f64, sigma_w: f64) -> (f64, f64, f64, f64) {
    let h = altitude_agl_m.max(MIN_ALT_AGL_M);
    let lw_low = h.min(LOW_ALT_TOP_M);
    let h_ft = h / FEET_TO_M;
    let factor = (0.177 + 0.000_823 * h_ft).powf(-1.2);
    let lu_low = (lw_low * factor).max(MIN_ALT_AGL_M);
    let blend = ((h - LOW_ALT_TOP_M) / (MED_ALT_START_M - LOW_ALT_TOP_M)).clamp(0.0, 1.0);
    let lu = lu_low + (HIGH_ALT_SCALE_M - lu_low) * blend;
    let lw = lw_low + (HIGH_ALT_SCALE_M - lw_low) * blend;
    let sigma_uv_ratio = 1.0 / (0.177 + 0.000_823 * h_ft.clamp(10.0, 2000.0)).powf(0.4);
    let sigma_u = sigma_w * (sigma_uv_ratio + (1.0 - sigma_uv_ratio) * blend);
    (lu, lw, sigma_u, sigma_w)
}

fn step_first_order(state: f64, noise: f64, dt: f64, tau: f64, sigma: f64) -> (f64, f64) {
    let a = (-dt / tau).exp();
    let next = a * state + sigma * (1.0 - a * a).max(0.0).sqrt() * noise;
    (next, next)
}

fn step_second_order(
    state: [f64; 2],
    noise: f64,
    dt: f64,
    tau: f64,
    sigma: f64,
) -> ([f64; 2], f64) {
    let x0 = state.first().copied().unwrap_or(0.0);
    let x1 = state.get(1).copied().unwrap_or(0.0);
    let a = (-dt / tau).exp();
    let b = (1.0 - a * a).max(0.0).sqrt();
    let n0 = a * x0 + b * noise;
    let n1 = a * x1 + (1.0 - a) * n0;
    let val = sigma * (0.5 * n0 + 0.5 * 3.0_f64.sqrt() * (n1 - n0));
    ([n0, n1], val)
}

impl Block for TurbulenceBlock {
    type Input = TurbulenceInput;
    type Output = TurbulenceOutput;
    type Snapshot = TurbulenceSnapshot;

    fn period(&self) -> TickSpan {
        self.config.period
    }

    fn step(&mut self, input: &Self::Input) -> Result<(), BlockError> {
        if !input.airspeed_m_s.is_finite()
            || !input.altitude_agl_m.is_finite()
            || !input.weather.turbulence_edr.is_finite()
            || input.weather.turbulence_edr < 0.0
        {
            return Err(BlockError::InputOutOfRange {
                block: "turbulence",
                input: "input",
                detail: "turbulence inputs must be finite with edr >= 0".into(),
            });
        }
        let edr = input.weather.turbulence_edr;
        let v = input.airspeed_m_s;
        if edr <= 0.0 || v <= MIN_AIRSPEED_M_S {
            self.u_state = 0.0;
            self.v_state = [0.0; 2];
            self.w_state = [0.0; 2];
            self.p_state = 0.0;
            self.last = TurbulenceOutput::default();
            return Ok(());
        }
        let sigma_w = (7.0 * edr).clamp(0.0, 12.0);
        let (lu, lw, sigma_u, _) = dryden_scales(input.altitude_agl_m, sigma_w);
        let dt = self.config.period.ticks() as f64 / TICKS_PER_SECOND as f64;
        let tau_u = (lu / v).max(1.0e-3);
        let tau_w = (lw / v).max(1.0e-3);
        let [nu, nv, nw, np] = [
            self.next_normal(),
            self.next_normal(),
            self.next_normal(),
            self.next_normal(),
        ];
        let (u_next, ug) = step_first_order(self.u_state, nu, dt, tau_u, sigma_u);
        let (v_next, vg) = step_second_order(self.v_state, nv, dt, tau_u, sigma_u);
        let (w_next, wg) = step_second_order(self.w_state, nw, dt, tau_w, sigma_w);
        let sigma_p = sigma_w * (0.8 / (lw * self.config.wingspan_m).sqrt()).clamp(0.01, 2.0);
        let tau_p = (4.0 * self.config.wingspan_m / (std::f64::consts::PI * v)).max(1.0e-3);
        let (p_next, pg) = step_first_order(self.p_state, np, dt, tau_p, sigma_p);
        let qg = ((wg - self.last.gust_body_m_s.z) / (v * dt).max(0.5)).clamp(-2.0, 2.0);
        let rg = (-(vg - self.last.gust_body_m_s.y) / (v * dt).max(0.5)).clamp(-2.0, 2.0);
        self.u_state = u_next;
        self.v_state = v_next;
        self.w_state = w_next;
        self.p_state = p_next;
        self.last = TurbulenceOutput {
            gust_body_m_s: DVec3::new(ug, vg, wg),
            angular_rate_rad_s: DVec3::new(pg, qg, rg),
        };
        Ok(())
    }

    fn output(&self) -> Self::Output {
        self.last
    }

    fn snapshot(&self) -> Self::Snapshot {
        TurbulenceSnapshot {
            rng_state: self.rng_state,
            u_state: self.u_state,
            v_state: self.v_state,
            w_state: self.w_state,
            p_state: self.p_state,
            last: self.last,
        }
    }

    fn restore(&mut self, snapshot: &Self::Snapshot) {
        self.rng_state = snapshot.rng_state;
        self.u_state = snapshot.u_state;
        self.v_state = snapshot.v_state;
        self.w_state = snapshot.w_state;
        self.p_state = snapshot.p_state;
        self.last = snapshot.last;
    }
}
