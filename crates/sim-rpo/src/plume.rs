//! Far-field vacuum exhaust plume of a reaction-control thruster and the
//! heating flux it imparts to adjacent hardware (Simons / Hoffman source-flow).

use core::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::Serialize;

/// Nozzle expansion ratio of a 22 N MR-106L thruster (`60:1`).
pub const MR_106L_EXPANSION_RATIO: f64 = 60.0;

/// Assumed frozen-chemistry exhaust ratio of specific heats `gamma`.
pub const ASSUMED_SPECIFIC_HEAT_RATIO: f64 = 1.3;

/// Assumed conical nozzle exit half-angle (`deg`).
pub const ASSUMED_NOZZLE_EXIT_HALF_ANGLE_DEG: f64 = 15.0;

/// Assumed time-averaged plume heating allowance (`W/m^2`).
pub const ASSUMED_ALLOWED_MEAN_HEATING_W_M2: f64 = 136.0;

/// Assumed orbit-averaged duty cycle of a single RCS thruster.
pub const ASSUMED_THRUSTER_DUTY: f64 = 0.02;

/// Outer layer of 2 mil aluminised polyimide MLI blanket (Sheldahl Red Book Rev E).
pub const BLANKET_OUTER_LAYER: OuterLayer = OuterLayer {
    emittance: 0.71,
    continuous_max_c: 290.0,
    intermittent_max_c: 400.0,
};

/// Thermal surface properties of a blanket outer layer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OuterLayer {
    /// Hemispherical emittance.
    pub emittance: f64,
    /// Highest continuous operating temperature (`C`).
    pub continuous_max_c: f64,
    /// Highest intermittent operating temperature (`C`).
    pub intermittent_max_c: f64,
}

impl OuterLayer {
    /// Equilibrium radiation temperature (`C`) under steady absorbed flux `heating_w_m2`.
    #[must_use]
    pub fn equilibrium_c(&self, heating_w_m2: f64) -> f64 {
        libm::pow(
            heating_w_m2.max(0.0) / (self.emittance * 5.670_374e-8),
            0.25,
        ) - 273.15
    }
}

const STEPS: u32 = 2_000;

/// A thruster's far-field vacuum plume.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Plume {
    /// Thrust (`N`).
    pub thrust_n: f64,
    /// Exhaust velocity (`m/s`).
    pub speed_m_s: f64,
    /// Nozzle exit Mach number.
    pub exit_mach: f64,
    /// Limiting off-axis angle the exhaust reaches (`rad`).
    pub limit_angle_rad: f64,
    /// Exponent of the cosine law `2 / (gamma - 1)`.
    pub exponent: f64,
    /// Integral of shape times cosine over the plume solid angle (`sr`).
    pub momentum_integral_sr: f64,
}

fn prandtl_meyer_rad(mach: f64, gamma: f64) -> f64 {
    let k = libm::sqrt((gamma + 1.0) / (gamma - 1.0));
    let b = libm::sqrt((mach * mach - 1.0).max(0.0));
    k * libm::atan(b / k) - libm::atan(b)
}

fn area_ratio(mach: f64, gamma: f64) -> f64 {
    let t = (2.0 / (gamma + 1.0)) * (1.0 + 0.5 * (gamma - 1.0) * mach * mach);
    libm::pow(t, 0.5 * (gamma + 1.0) / (gamma - 1.0)) / mach
}

impl Plume {
    /// Plume of a thruster of `thrust_n` and `isp_s` with `gamma = 1.3`.
    #[must_use]
    pub fn of(thrust_n: f64, isp_s: f64) -> Self {
        Self::with_gamma(thrust_n, isp_s, ASSUMED_SPECIFIC_HEAT_RATIO)
    }

    /// Plume as [`Self::of`] with explicit specific-heat ratio `gamma`.
    #[must_use]
    pub fn with_gamma(thrust_n: f64, isp_s: f64, gamma: f64) -> Self {
        let (mut lo, mut hi) = (1.0_f64, 50.0_f64);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if area_ratio(mid, gamma) < MR_106L_EXPANSION_RATIO {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let exit_mach = 0.5 * (lo + hi);
        let turn_max = FRAC_PI_2 * (libm::sqrt((gamma + 1.0) / (gamma - 1.0)) - 1.0);
        let limit = (turn_max - prandtl_meyer_rad(exit_mach, gamma)
            + ASSUMED_NOZZLE_EXIT_HALF_ANGLE_DEG.to_radians())
        .min(PI);
        let mut plume = Self {
            thrust_n,
            speed_m_s: isp_s * 9.806_65,
            exit_mach,
            limit_angle_rad: limit,
            exponent: 2.0 / (gamma - 1.0),
            momentum_integral_sr: 1.0,
        };
        let d = limit / f64::from(STEPS);
        plume.momentum_integral_sr = (0..STEPS)
            .map(|k| {
                let t = (f64::from(k) + 0.5) * d;
                TAU * plume.shape(t) * libm::cos(t) * libm::sin(t) * d
            })
            .sum();
        plume
    }

    /// Flux per solid angle at `angle_rad` off the axis, relative to axis.
    #[must_use]
    pub fn shape(&self, angle_rad: f64) -> f64 {
        if angle_rad >= self.limit_angle_rad {
            return 0.0;
        }
        libm::pow(
            libm::cos(FRAC_PI_2 * angle_rad / self.limit_angle_rad),
            self.exponent,
        )
    }

    /// Momentum flux `rho u^2` at `distance_m` and `angle_rad` (`Pa`).
    #[must_use]
    pub fn momentum_flux_pa(&self, distance_m: f64, angle_rad: f64) -> f64 {
        self.thrust_n * self.shape(angle_rad)
            / (self.momentum_integral_sr * distance_m * distance_m).max(1.0e-12)
    }

    /// Kinetic energy flux while the thruster fires (`W/m^2`).
    #[must_use]
    pub fn heating_w_m2(&self, distance_m: f64, angle_rad: f64) -> f64 {
        0.5 * self.speed_m_s * self.momentum_flux_pa(distance_m, angle_rad)
    }

    /// Share of axial thrust carried outside a cone of `half_angle_deg`.
    #[must_use]
    pub fn momentum_outside(&self, half_angle_deg: f64) -> f64 {
        let from = half_angle_deg.to_radians().min(self.limit_angle_rad);
        let d = (self.limit_angle_rad - from) / f64::from(STEPS);
        (0..STEPS)
            .map(|k| {
                let t = from + (f64::from(k) + 0.5) * d;
                TAU * self.shape(t) * libm::cos(t) * libm::sin(t) * d
            })
            .sum::<f64>()
            / self.momentum_integral_sr
    }

    /// Distance beyond which time-averaged heating at `angle_rad` stays inside
    /// [`ASSUMED_ALLOWED_MEAN_HEATING_W_M2`] at [`ASSUMED_THRUSTER_DUTY`] (`m`).
    #[must_use]
    pub fn keep_out_distance_m(&self, angle_rad: f64) -> f64 {
        libm::sqrt(
            self.heating_w_m2(1.0, angle_rad) * ASSUMED_THRUSTER_DUTY
                / ASSUMED_ALLOWED_MEAN_HEATING_W_M2,
        )
    }
}
