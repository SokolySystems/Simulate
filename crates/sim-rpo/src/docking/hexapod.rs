//! Six-actuator platform carrying the capture ring: joint geometry and
//! slip-limited actuator law.

use glam::DVec3;

use super::mechanism_sources::ACTUATOR_COUNT;
use super::mechanism_spec::HexapodSpec;

/// Time over which a commanded length change is blended in, s.
const COMMAND_BLEND_S: f64 = 0.2;

/// Ring extension the retraction aims at, m.
pub const RETRACTED_EXTENSION_M: f64 = -0.003;

/// Ring extension of the retracted end stop, m.
const STOP_EXTENSION_M: f64 = -0.006;

/// Command issued to every actuator during one sequence phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegCommand {
    /// Length the held position moves toward, m; `None` holds it.
    pub target_m: Option<f64>,
    /// Rate at which it moves, `m/s`.
    pub rate_m_s: f64,
    /// Slip force, N.
    pub slip_n: f64,
}

/// Force of one actuator and the rate of its held length.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegResponse {
    /// Force along the actuator, positive pushing the ring away, N.
    pub force_n: f64,
    /// Rate of the held length, `m/s`.
    pub held_rate_m_s: f64,
}

impl HexapodSpec {
    /// Base joint of actuator `i` in the servicer port frame.
    #[must_use]
    pub fn base_joint(&self, i: usize) -> DVec3 {
        let (pair, side) = pair_side(i);
        let az = pair + side * self.pair_half_angle_rad;
        DVec3::new(
            self.base_radius_m * libm::cos(az),
            self.base_radius_m * libm::sin(az),
            -self.base_depth_m,
        )
    }

    /// Ring joint of actuator `i` in the ring frame.
    #[must_use]
    pub fn ring_joint(&self, i: usize) -> DVec3 {
        let (pair, side) = pair_side(i);
        let sixty = core::f64::consts::FRAC_PI_3;
        let az = pair + side * (sixty - self.pair_half_angle_rad);
        DVec3::new(
            self.ring_radius_m * libm::cos(az),
            self.ring_radius_m * libm::sin(az),
            0.0,
        )
    }

    /// Actuator length with the ring centred at `extension_m` above the hard-capture plane.
    #[must_use]
    pub fn length_at(&self, extension_m: f64) -> f64 {
        (self.ring_joint(0) + DVec3::Z * extension_m - self.base_joint(0)).length()
    }

    /// Force and held-length rate of an actuator under `command`.
    #[must_use]
    pub fn respond(
        &self,
        command: &LegCommand,
        length_m: f64,
        rate_m_s: f64,
        held_m: f64,
    ) -> LegResponse {
        let trial = self.stiffness_n_m * (held_m - length_m) - self.damping_n_s_m * rate_m_s;
        let limited = trial.clamp(-command.slip_n, command.slip_n);
        let commanded = command.target_m.map_or(0.0, |target| {
            ((target - held_m) / COMMAND_BLEND_S).clamp(-command.rate_m_s, command.rate_m_s)
        });
        let slip = (trial - limited) / (self.stiffness_n_m * self.slip_time_s);
        let (shortest, longest) = (
            self.length_at(STOP_EXTENSION_M),
            self.length_at(self.max_extension_m),
        );
        let stop = self.stop_stiffness_n_m
            * ((shortest - length_m).max(0.0) - (length_m - longest).max(0.0));
        LegResponse {
            force_n: limited + stop,
            held_rate_m_s: commanded - slip,
        }
    }
}

fn pair_side(i: usize) -> (f64, f64) {
    let pair = (i % ACTUATOR_COUNT) / 2;
    let side = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let pair_az = core::f64::consts::FRAC_PI_3 * (1.0 + 2.0 * pair as f64);
    (pair_az, side)
}
